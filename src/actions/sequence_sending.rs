use std::collections::HashMap;

use laravel::db::{self, Json};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::actions::campaign_results::record_failure;
use crate::actions::campaigns::{BROADCASTS, sending_time};
use crate::actions::sending_limits;
use crate::actions::sequences::{current_steps, last_replies, lock_company, problem, stop};
use crate::config::services::WhatsApp;
use crate::http::resources::ContactResource;
use crate::jobs::SendMessage;
use crate::models::{
    Company, Contact, Direction, EnrollmentStatus, Message, MessageSource, MessageStatus, Sequence, SequenceEnrollment,
    SequenceStep, StopReason,
};

const BATCH: u64 = 100;
/// The scheduler runs every minute, so it never hands out more messages than fit into one.
const RUN_SECONDS: i64 = 60;

/// Sends every sequence message that is due. Safe to run at the same time in several processes: a company's messages
/// are handed out one batch at a time under a lock on the company, and each person moves on in the same transaction that
/// saves their message.
pub async fn send_due() -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let waiting = SequenceEnrollment::in_progress()
        & (SequenceEnrollment::next_step_id.is_null() | SequenceEnrollment::next_send_at.le(now));
    let company_ids = Company::query()
        .has_where(
            Company::sequences,
            Sequence::active.eq(true) & Sequence::sequence_enrollments.exists_where(waiting),
        )
        .order_by(Company::id)
        .pluck(Company::id)
        .await?;

    for company_id in company_ids {
        loop {
            match Box::pin(run_batch(company_id)).await {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => {
                    // One company's problem must not hold up the others...
                    laravel::report(error);
                    break;
                }
            }
        }
    }

    Ok(())
}

struct ActiveSequence {
    sequence: Sequence,
    steps: Vec<SequenceStep>,
    /// Steps that wait until someone fixes them, such as those with a template that isn't approved.
    blocked: Vec<i64>,
}

/// Takes the next people whose turn it is, and returns whether there may be more.
async fn run_batch(company_id: i64) -> laravel::Result<bool> {
    db::transaction_with_attempts(3, async |_| {
        let company = lock_company(company_id).await?;
        if company.is_suspended() {
            return Ok(false);
        }

        let sequences = active_sequences(&company).await?;
        if plan_batch(&company, &sequences).await? {
            return Ok(true);
        }

        send_batch(company, &sequences).await
    })
    .await
}

async fn active_sequences(company: &Company) -> laravel::Result<HashMap<i64, ActiveSequence>> {
    let mut active = HashMap::new();

    for sequence in company.sequences().filter(Sequence::active.eq(true)).get().await? {
        let steps = current_steps(&sequence).await?;
        let mut blocked = Vec::new();
        for step in &steps {
            if problem(step).await?.is_some() {
                blocked.push(step.id);
            }
        }

        active.insert(
            sequence.id,
            ActiveSequence {
                sequence,
                steps,
                blocked,
            },
        );
    }

    Ok(active)
}

/// Works out what comes next for people whose sequence changed or was switched on, and returns whether there were any.
async fn plan_batch(company: &Company, sequences: &HashMap<i64, ActiveSequence>) -> laravel::Result<bool> {
    let now = laravel::now().timestamp();
    let ids: Vec<i64> = sequences.keys().copied().collect();
    let enrollments = SequenceEnrollment::query()
        .filter(SequenceEnrollment::sequence_id.is_in(&ids))
        .filter(SequenceEnrollment::in_progress() & SequenceEnrollment::next_step_id.is_null())
        .order_by(SequenceEnrollment::id)
        .limit(BATCH)
        // Someone else may be stopping them right now, and waiting for that could end in a deadlock...
        .skip_locked()
        .get()
        .await?;
    let found = !enrollments.is_empty();

    for mut enrollment in enrollments {
        let active = &sequences[&enrollment.sequence_id];

        match enrollment.next_of(&active.steps) {
            Some(step) => {
                let next_send_at = turn_of(&enrollment, active, step, company, now)?;
                update!(enrollment {
                    next_step_id: step.id,
                    next_send_at,
                })
                .await?;
            }
            None => finish(&mut enrollment).await?,
        }
    }

    Ok(found)
}

/// Sends the next messages that are due, as far as the sending limit and speed allow, and returns whether there may be
/// more. People who can't get theirs yet simply stay due.
async fn send_batch(company: Company, sequences: &HashMap<i64, ActiveSequence>) -> laravel::Result<bool> {
    let now = laravel::now().timestamp();
    let starts_at = company.sequencing_until.map_or(now, |until| until.max(now));
    let room = room(now, starts_at).min(sending_limits::left(&company).await?);
    if room == 0 || !company.whatsapp_account().exists().await? {
        return Ok(false);
    }

    let ids: Vec<i64> = sequences.keys().copied().collect();
    let blocked: Vec<i64> = sequences.values().flat_map(|active| active.blocked.clone()).collect();
    let enrollments = SequenceEnrollment::query()
        .with(SequenceEnrollment::contact.with((Contact::contact_lists, Contact::tags, Contact::custom_attributes)))
        .filter(SequenceEnrollment::sequence_id.is_in(&ids))
        .filter(SequenceEnrollment::in_progress() & SequenceEnrollment::next_send_at.le(now))
        .filter(SequenceEnrollment::next_step_id.is_not_in(&blocked))
        .order_by(SequenceEnrollment::next_send_at)
        .order_by(SequenceEnrollment::id)
        .limit(BATCH)
        .skip_locked()
        .get()
        .await?;
    if enrollments.is_empty() {
        return Ok(false);
    }

    let contact_ids: Vec<i64> = enrollments.iter().map(|enrollment| enrollment.contact_id).collect();
    let replies: HashMap<i64, Timestamp> = last_replies(&contact_ids).await?.into_iter().collect();
    let mut sent = 0;

    for mut enrollment in enrollments {
        let active = &sequences[&enrollment.sequence_id];
        let contact = enrollment.contact.clone();

        if let Some(reason) = reason_to_stop(&enrollment, &contact, &active.sequence, &replies) {
            stop(
                SequenceEnrollment::query().filter(SequenceEnrollment::id.eq(enrollment.id)),
                reason,
            )
            .await?;
            continue;
        }

        let Some(step) = enrollment.next_of(&active.steps) else {
            finish(&mut enrollment).await?;
            continue;
        };
        // The step's hours may be over by now, when the scheduler or the sending limit was in the way...
        let next_send_at = turn_of(&enrollment, active, step, &company, now)?;
        if next_send_at > now || active.blocked.contains(&step.id) {
            update!(enrollment {
                next_step_id: step.id,
                next_send_at,
            })
            .await?;
            continue;
        }

        if sent == room {
            break;
        }
        if let Some(message) = save_message(&company, step, &contact).await? {
            SendMessage { message }
                .dispatch()
                .on_queue(BROADCASTS)
                .delay(starts_at + sending_time(sent))
                .await?;
            sent += 1;
        }
        move_on(&mut enrollment, active, step, &company, now).await?;
    }

    if sent > 0 {
        let mut company = sending_limits::reserve(company.id, sent).await?;
        update!(company {
            sequencing_until: starts_at + sending_time(sent)
        })
        .await?;
    }

    Ok(true)
}

/// How many more messages can go out before the scheduler runs again.
fn room(now: Timestamp, starts_at: Timestamp) -> i64 {
    let rate = laravel::config().section::<WhatsApp>().broadcasts_per_second.max(1);
    let taken = starts_at.duration_since(now).as_millis();
    let free = i128::from(RUN_SECONDS * 1000) - taken;

    i64::try_from(free.max(0) * i128::from(rate) / 1000).unwrap_or(i64::MAX)
}

/// When the step may go out to this person, but never before `now`. Compare the result with that same moment, as the
/// clock has moved on since and everyone who is due would seem to be early.
fn turn_of(
    enrollment: &SequenceEnrollment,
    active: &ActiveSequence,
    step: &SequenceStep,
    company: &Company,
    now: Timestamp,
) -> laravel::Result<Timestamp> {
    let paused = active.sequence.paused_seconds - enrollment.paused_seconds;
    let at = step.send_at(enrollment.waiting_since, paused, &company.timezone)?;

    step.next_opening(at.max(now), &company.timezone)
}

/// Things that may have changed without the sequence noticing, such as rules that were added later.
fn reason_to_stop(
    enrollment: &SequenceEnrollment,
    contact: &Contact,
    sequence: &Sequence,
    replies: &HashMap<i64, Timestamp>,
) -> Option<StopReason> {
    let replied = replies
        .get(&contact.id)
        .is_some_and(|replied_at| *replied_at > enrollment.created_at);

    if !contact.subscribed {
        Some(StopReason::Unsubscribed)
    } else if sequence.stop_on_reply && replied {
        Some(StopReason::Replied)
    } else if sequence
        .stop_rules
        .already_true(&ContactResource::from(contact.clone()))
    {
        Some(StopReason::Rule)
    } else {
        None
    }
}

/// Saves the message, and returns it unless it failed right away because the contact lacks a detail that it needs.
async fn save_message(company: &Company, step: &SequenceStep, contact: &Contact) -> laravel::Result<Option<Message>> {
    let template = step
        .message_template
        .as_ref()
        .expect("steps without a template are blocked");
    let values = &step.template_values;
    let body_params = contact.personalize_all(&values.body_params);
    let button_params = contact.personalize_all(&values.button_params);
    let mut texts = values.body_params.iter().chain(&values.button_params);
    let is_incomplete = texts.any(|text| contact.missing_detail(text).is_some())
        || body_params.iter().any(|value| value.trim().is_empty());

    let mut message = create!(Message {
        company_id: company.id,
        contact_id: contact.id,
        sequence_step_id: step.id,
        message_template_id: template.id,
        body: template.render(&body_params),
        template_params: Json(body_params),
        template_header_media_id: values.header_media_id.or(template.header_media_id),
        template_button_params: Json(button_params),
        direction: Direction::Outbound,
        source: MessageSource::Sequence,
        status: MessageStatus::Queued,
    })
    .await?;
    if !is_incomplete {
        return Ok(Some(message));
    }

    let error = "This contact lacks a detail that the message needs, and the sequence has nothing to say instead.";
    record_failure(&mut message, Some(error.to_owned()), None).await?;

    Ok(None)
}

async fn move_on(
    enrollment: &mut SequenceEnrollment,
    active: &ActiveSequence,
    step: &SequenceStep,
    company: &Company,
    now: Timestamp,
) -> laravel::Result<()> {
    let mut passed_step_ids = enrollment.passed_step_ids.to_vec();
    passed_step_ids.push(step.id);
    update!(enrollment {
        passed_step_ids: Json(passed_step_ids),
        waiting_since: now,
        paused_seconds: active.sequence.paused_seconds,
    })
    .await?;

    match enrollment.next_of(&active.steps) {
        Some(next) => {
            let next_send_at = next.send_at(now, 0, &company.timezone)?;
            update!(enrollment {
                next_step_id: next.id,
                next_send_at,
            })
            .await?;

            Ok(())
        }
        None => finish(enrollment).await,
    }
}

async fn finish(enrollment: &mut SequenceEnrollment) -> laravel::Result<()> {
    update!(enrollment {
        status: EnrollmentStatus::Finished,
        active_contact_id: None::<i64>,
        next_step_id: None::<i64>,
        next_send_at: None::<Timestamp>,
        ended_at: laravel::now(),
    })
    .await?;

    Ok(())
}

/// Puts messages on the queue again that a process saved without getting that far, because it stopped in between.
/// `SendMessage` ignores the ones that did go out.
pub async fn queue_forgotten() -> laravel::Result<()> {
    let forgotten = || {
        Message::sequence_step_id.is_not_null()
            & Message::status.eq(MessageStatus::Queued)
            & Message::updated_at.lt(laravel::now().timestamp() - 1.hour())
    };

    for message in Message::query()
        .filter(forgotten())
        .order_by(Message::id)
        .limit(1000)
        .get()
        .await?
    {
        let claimed = update!(Message::query().filter(Message::id.eq(message.id) & forgotten()) {
            updated_at: laravel::now()
        })
        .await?;
        if claimed == 1 {
            SendMessage { message }.dispatch().on_queue(BROADCASTS).await?;
        }
    }

    Ok(())
}
