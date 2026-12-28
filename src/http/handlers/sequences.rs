use std::collections::{BTreeMap, HashMap};

use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, invalid};
use serde::Serialize;

use crate::actions::{sending_limits, sequences, templates};
use crate::http::handlers::contacts::{lists_in, tags_in};
use crate::http::handlers::conversations::media_in;
use crate::models::{
    Company, Contact, ContactAttribute, ContactList, EnrollmentStatus, MessageStatus, MessageTemplate, SegmentField,
    SegmentOperator, Sequence, SequenceEnrollment, SequenceRules, SequenceStep, Tag, TemplateStatus, TemplateValues,
    WaitUnit,
};

#[laravel::input]
#[validate(authenticated)]
pub struct SequenceForm {
    #[validate(required, max_length(100))]
    name: String,
    start_rules: SequenceRules,
    stop_rules: SequenceRules,
    #[serde(default)]
    stop_on_reply: bool,
    #[serde(default)]
    can_rejoin: bool,
    #[validate(required, max_items(50))]
    steps: Vec<StepForm>,
}

#[laravel::input]
pub struct StepForm {
    /// Set for a step that is there already, so that people who got it don't get it again.
    id: Option<i64>,
    #[validate(min_value(0), max_value(999), label = "wait")]
    wait_amount: i32,
    wait_unit: WaitUnit,
    #[serde(default)]
    #[validate(max_items(7), each(min_value(1), max_value(7)), label = "day")]
    weekdays: Vec<i8>,
    #[validate(regex(r"\A([01][0-9]|2[0-3]):[0-5][0-9]\z"), label = "first time")]
    send_from: Option<String>,
    #[validate(regex(r"\A([01][0-9]|2[0-3]):[0-5][0-9]\z"), label = "last time")]
    send_until: Option<String>,
    message_template_id: i64,
    header_media_id: Option<i64>,
    #[serde(default)]
    #[validate(max_items(20), each(max_length(1024)))]
    body_params: Vec<Option<String>>,
    #[serde(default)]
    #[validate(max_items(10), each(max_length(2000)))]
    button_params: Vec<Option<String>>,
}

impl StepForm {
    /// Blank values arrive as `None`, and `templates::check_values` explains them better than a missing item would be.
    fn template_values(&self) -> TemplateValues {
        let texts = |values: &[Option<String>]| values.iter().map(|value| value.clone().unwrap_or_default()).collect();

        TemplateValues {
            header_media_id: self.header_media_id,
            body_params: texts(&self.body_params),
            button_params: texts(&self.button_params),
        }
    }
}

/// Narrows down the people in a sequence.
#[laravel::query]
#[derive(Serialize)]
pub struct EnrollmentFilters {
    #[validate(max_length(100))]
    search: Option<String>,
    status: Option<EnrollmentStatus>,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let sequences = company
        .sequences()
        .with_count(Sequence::current_steps)
        .order_by(Sequence::id.desc())
        .get()
        .await?;
    let ids: Vec<i64> = sequences.iter().map(|sequence| sequence.id).collect();
    let mut counts: BTreeMap<i64, BTreeMap<String, i64>> = BTreeMap::new();
    for (id, status, count) in enrollment_counts(&ids).await? {
        counts.entry(id).or_default().insert(status, count);
    }

    Ok(inertia::render("Sequences/Index", props! { sequences, counts }))
}

pub async fn create(company: Company) -> laravel::Result<Page> {
    form(&company, None).await
}

pub async fn store(company: Company, Valid(input): Valid<SequenceForm>) -> laravel::Result<Redirect> {
    check(&company, &input, &[]).await?;

    let sequence = db::transaction(async |_| {
        let sequence = create!(Sequence {
            company: &company,
            name: &input.name,
            start_rules: input.start_rules.clone(),
            stop_rules: input.stop_rules.clone(),
            stop_on_reply: input.stop_on_reply,
            can_rejoin: input.can_rejoin,
        })
        .await?;
        save_steps(&sequence, &input.steps).await?;

        Ok(sequence)
    })
    .await?;

    inertia::flash("success", "Sequence saved. Nobody joins it until you switch it on.")?;

    Ok(redirect!(show, &company, &sequence))
}

pub async fn show(
    company: Company,
    sequence: Sequence,
    Query(filters): Query<EnrollmentFilters>,
) -> laravel::Result<Page> {
    let steps = sequences::current_steps(&sequence).await?;
    let mut problems = BTreeMap::new();
    for step in &steps {
        if let Some(problem) = sequences::problem(step).await? {
            problems.insert(step.id, problem);
        }
    }
    let results = results(&sequence).await?;
    let removed_steps: Vec<SequenceStep> = sequence
        .sequence_steps()
        .with(SequenceStep::message_template)
        .filter(SequenceStep::removed_at.is_not_null())
        .order_by(SequenceStep::id)
        .get()
        .await?
        .into_iter()
        .filter(|step| results.contains_key(&step.id))
        .collect();

    let counts: BTreeMap<String, i64> = enrollment_counts(&[sequence.id])
        .await?
        .into_iter()
        .map(|(_, status, count)| (status, count))
        .collect();
    let waiting: HashMap<i64, i64> = db::table("sequence_enrollments")
        .select(("next_step_id", col("*").count()))
        .filter(col("sequence_id").eq(sequence.id) & col("next_step_id").is_not_null())
        .group_by(["next_step_id"])
        .get::<(i64, i64)>()
        .await?
        .into_iter()
        .collect();
    let matching = if sequence.active && sequence.start_rules.can_be_already_true() {
        Some(sequences::waiting_outside(&sequence).count().await?)
    } else {
        None
    };

    let enrollments = sequence
        .sequence_enrollments()
        .when_some(filters.status, |enrollments, status| {
            enrollments.filter(SequenceEnrollment::status.eq(status))
        })
        .when_some(filters.search.as_ref(), |enrollments, search| {
            let mut matches = Contact::name.contains(search);
            let digits = Contact::normalize_phone(search);
            if !digits.is_empty() {
                matches |= Contact::phone.contains(&digits);
            }

            enrollments.has_where(SequenceEnrollment::contact, matches)
        })
        .with(SequenceEnrollment::contact)
        .order_by(SequenceEnrollment::id.desc())
        .paginate(25)
        .await?
        .with_query_string();

    Ok(inertia::render(
        "Sequences/Show",
        props! {
            sequence, steps, removed_steps, problems, results, counts, waiting, matching, enrollments, filters,
            lists => lists_in(company.id).await?,
            tags => tags_in(company.id).await?,
            sends_left => sending_limits::left(&company).await?,
            daily_limit => company.daily_template_limit,
            timezone => &company.timezone,
        },
    ))
}

pub async fn edit(company: Company, sequence: Sequence) -> laravel::Result<Page> {
    form(&company, Some(sequence)).await
}

pub async fn update(
    company: Company,
    sequence: Sequence,
    Valid(input): Valid<SequenceForm>,
) -> laravel::Result<Redirect> {
    check(&company, &input, &sequences::current_steps(&sequence).await?).await?;

    sequences::change(&sequence, async |mut sequence| {
        update!(sequence {
            name: &input.name,
            start_rules: input.start_rules.clone(),
            stop_rules: input.stop_rules.clone(),
            stop_on_reply: input.stop_on_reply,
            can_rejoin: input.can_rejoin,
        })
        .await?;

        save_steps(&sequence, &input.steps).await
    })
    .await?;

    inertia::flash("success", "Sequence saved.")?;

    Ok(redirect!(show, &company, &sequence))
}

pub async fn destroy(company: Company, sequence: Sequence) -> laravel::Result<Redirect> {
    sequences::delete(sequence).await?;

    inertia::flash(
        "success",
        "Sequence deleted. Messages that were sent stay in the inbox.",
    )?;

    Ok(redirect!(index, &company))
}

async fn form(company: &Company, sequence: Option<Sequence>) -> laravel::Result<Page> {
    let steps = match &sequence {
        Some(sequence) => sequences::current_steps(sequence).await?,
        None => Vec::new(),
    };
    // Templates that steps use already stay on offer, even if WhatsApp has withdrawn its approval since...
    let used: Vec<i64> = steps.iter().filter_map(|step| step.message_template_id).collect();
    let templates = company
        .message_templates()
        .filter(MessageTemplate::is_approved() | MessageTemplate::id.is_in(&used))
        .order_by(MessageTemplate::name)
        .get()
        .await?;
    let media_ids = templates
        .iter()
        .filter_map(|template| template.header_media_id)
        .chain(steps.iter().filter_map(|step| step.template_values.header_media_id))
        .collect();

    Ok(inertia::render(
        "Sequences/Form",
        props! {
            sequence,
            steps,
            templates,
            media => media_in(company.id, media_ids).await?,
            lists => lists_in(company.id).await?,
            tags => tags_in(company.id).await?,
            attribute_names => ContactAttribute::names_for(company.id).await?,
            timezone => &company.timezone,
        },
    ))
}

/// Updates the steps that were kept, adds the new ones and removes the others, in the given order.
async fn save_steps(sequence: &Sequence, steps: &[StepForm]) -> laravel::Result<()> {
    let kept: Vec<i64> = steps.iter().filter_map(|step| step.id).collect();
    update!(sequence.current_steps().filter(SequenceStep::id.is_not_in(&kept)) {
        removed_at: laravel::now()
    })
    .await?;

    for (position, step) in (0..).zip(steps) {
        match step.id {
            Some(id) => {
                update!(sequence.current_steps().filter(SequenceStep::id.eq(id)) {
                    position,
                    wait_amount: step.wait_amount,
                    wait_unit: step.wait_unit,
                    weekdays: &step.weekdays,
                    send_from: &step.send_from,
                    send_until: &step.send_until,
                    message_template_id: step.message_template_id,
                    template_values: step.template_values(),
                })
                .await?;
            }
            None => {
                create!(SequenceStep {
                    sequence: sequence,
                    position,
                    wait_amount: step.wait_amount,
                    wait_unit: step.wait_unit,
                    weekdays: &step.weekdays,
                    send_from: &step.send_from,
                    send_until: &step.send_until,
                    message_template_id: step.message_template_id,
                    template_values: step.template_values(),
                })
                .await?;
            }
        }
    }

    Ok(())
}

async fn check(company: &Company, input: &SequenceForm, current: &[SequenceStep]) -> laravel::Result<()> {
    if input.start_rules.conditions.is_empty() {
        invalid!("start_rules.conditions" => "Choose at least one thing that starts the sequence.");
    }

    let mut errors = InvalidInput::new();
    check_rules(company, "start_rules", &input.start_rules, &mut errors).await?;
    check_rules(company, "stop_rules", &input.stop_rules, &mut errors).await?;
    for (index, step) in input.steps.iter().enumerate() {
        check_step(company, index, step, current, &mut errors).await?;
    }

    if errors.is_empty() { Ok(()) } else { Err(errors.into()) }
}

async fn check_rules(
    company: &Company,
    field: &str,
    rules: &SequenceRules,
    errors: &mut InvalidInput,
) -> laravel::Result<()> {
    for (index, condition) in rules.conditions.iter().enumerate() {
        let id: i64 = condition.value.parse().unwrap_or_default();
        let is_known = match condition.field {
            SegmentField::List => !ContactList::ids_in(company.id, &[id]).await?.is_empty(),
            SegmentField::Tag => !Tag::ids_in(company.id, &[id]).await?.is_empty(),
            SegmentField::Attribute => true,
        };
        if !is_known {
            errors.add(format!("{field}.conditions.{index}.value"), "Choose a list or tag.");
        }

        let is_comparison = !matches!(condition.operator, SegmentOperator::Equals | SegmentOperator::NotEquals);
        if is_comparison && condition.field != SegmentField::Attribute {
            errors.add(
                format!("{field}.conditions.{index}.operator"),
                "Contacts can only be added to or removed from lists and tags.",
            );
        }
    }

    Ok(())
}

async fn check_step(
    company: &Company,
    index: usize,
    step: &StepForm,
    current: &[SequenceStep],
    errors: &mut InvalidInput,
) -> laravel::Result<()> {
    let field = |name: &str| format!("steps.{index}.{name}");
    let existing = current.iter().find(|current| Some(current.id) == step.id);

    if step.id.is_some() && existing.is_none() {
        errors.add(
            field("message_template_id"),
            "Someone removed this message in the meantime. Reload the page.",
        );
        return Ok(());
    }
    if index > 0 && step.wait_amount == 0 {
        errors.add(
            field("wait_amount"),
            "Wait at least a minute after the previous message.",
        );
    }
    let from = step.send_from.as_deref().unwrap_or("00:00");
    if step.send_until.as_deref().is_some_and(|until| until <= from) {
        errors.add(field("send_until"), "Choose a time after the first one.");
    }

    let values = step.template_values();
    let is_unchanged = existing.is_some_and(|existing| {
        existing.message_template_id == Some(step.message_template_id) && existing.template_values == values
    });
    if is_unchanged {
        return Ok(());
    }

    let template = company
        .message_templates()
        .filter(MessageTemplate::id.eq(step.message_template_id))
        .first()
        .await?;
    let Some(template) = template.filter(|template| template.status == TemplateStatus::Approved) else {
        errors.add(
            field("message_template_id"),
            "Choose a template that WhatsApp has approved.",
        );
        return Ok(());
    };

    for result in [
        templates::check_values(&template, &values).await,
        templates::check_details(company.id, &values).await,
    ] {
        let Err(error) = result else { continue };
        match error.downcast_ref::<InvalidInput>() {
            Some(invalid) => {
                for (name, messages) in invalid.errors() {
                    for message in messages {
                        errors.add(field(name), message);
                    }
                }
            }
            None => return Err(error),
        }
    }

    Ok(())
}

/// How many people are in each of the sequences, have finished it, or were stopped.
async fn enrollment_counts(sequence_ids: &[i64]) -> laravel::Result<Vec<(i64, String, i64)>> {
    db::table("sequence_enrollments")
        .select(("sequence_id", "status", col("*").count()))
        .filter(col("sequence_id").is_in(sequence_ids))
        .group_by(["sequence_id", "status"])
        .get()
        .await
}

/// How far the messages of each step got. A message that was read was also sent and delivered, so it counts as those.
#[derive(Default, Serialize)]
struct StepResults {
    queued: i64,
    sent: i64,
    delivered: i64,
    read: i64,
    failed: i64,
}

async fn results(sequence: &Sequence) -> laravel::Result<BTreeMap<i64, StepResults>> {
    let steps = db::table("sequence_steps")
        .select(["id"])
        .filter(col("sequence_id").eq(sequence.id));
    let counts: Vec<(i64, MessageStatus, i64)> = db::table("messages")
        .select(("sequence_step_id", "status", col("*").count()))
        .filter(col("sequence_step_id").is_in(steps))
        .group_by(["sequence_step_id", "status"])
        .get()
        .await?;

    let mut results: BTreeMap<i64, StepResults> = BTreeMap::new();
    for (step_id, status, count) in counts {
        let step = results.entry(step_id).or_default();
        match status {
            MessageStatus::Queued => step.queued += count,
            MessageStatus::Failed => step.failed += count,
            MessageStatus::Sent | MessageStatus::Delivered | MessageStatus::Read => {
                step.sent += count;
                if status != MessageStatus::Sent {
                    step.delivered += count;
                }
                if status == MessageStatus::Read {
                    step.read += count;
                }
            }
            MessageStatus::Received => {}
        }
    }

    Ok(results)
}
