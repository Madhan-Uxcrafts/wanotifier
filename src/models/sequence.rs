use laravel::db::{self, Condition, Json};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Time};
use serde::{Deserialize, Serialize};

use crate::models::{
    Company, Contact, Message, MessageTemplate, SegmentCondition, SegmentField, SegmentOperator, TemplateValues,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RuleJoin {
    #[default]
    Any,
    All,
}

/// What must happen to a contact to start or stop a sequence. A list or tag that a contact must “equal” is one that
/// they are given, and one that they must “not equal” is one that they lose.
#[laravel::input]
#[derive(Clone, Debug, Default, PartialEq, Serialize, db::Json)]
pub struct SequenceRules {
    pub joined_by: RuleJoin,
    #[serde(default)]
    #[validate(max_items(10))]
    pub conditions: Vec<SegmentCondition>,
}

/// Templates that go out one after another to each contact who joins.
#[model]
pub struct Sequence {
    pub id: i64,
    pub company_id: i64,
    pub name: String,
    #[default]
    pub active: bool,
    pub start_rules: SequenceRules,
    pub stop_rules: SequenceRules,
    #[default]
    pub stop_on_reply: bool,
    /// Whether someone who went through it, or left it, may join another time.
    #[default]
    pub can_rejoin: bool,
    pub paused_at: Option<Timestamp>,
    /// How long it was switched off in total, which its contacts' waits leave out.
    #[default]
    pub paused_seconds: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    /// Every step there ever was, as the results of removed ones stay.
    #[has_many]
    pub sequence_steps: HasMany<SequenceStep>,
    #[has_many(filter = SequenceStep::removed_at.is_null())]
    pub current_steps: HasMany<SequenceStep>,
    #[has_many]
    pub sequence_enrollments: HasMany<SequenceEnrollment>,
}

impl Sequence {
    /// The company's first sequence with a rule about this list or tag.
    pub async fn using(company_id: i64, field: SegmentField, id: i64) -> laravel::Result<Option<Sequence>> {
        let sequences = Sequence::query()
            .filter(Sequence::company_id.eq(company_id))
            .order_by(Sequence::name)
            .get()
            .await?;

        Ok(sequences.into_iter().find(|sequence| {
            let rules = [&sequence.start_rules, &sequence.stop_rules];

            rules
                .iter()
                .flat_map(|rules| &rules.conditions)
                .any(|condition| condition.field == field && condition.value == id.to_string())
        }))
    }
}

#[factory(Sequence)]
pub struct SequenceFactory;

impl SequenceFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Sequence> {
        create!(Sequence {
            company: Company::factory(),
            name: fake.sentence(),
            active: true,
            start_rules: SequenceRules::default(),
            stop_rules: SequenceRules::default(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum WaitUnit {
    Minutes,
    Hours,
    Days,
}

/// One message of a sequence, and how long after the previous one (or after joining) it goes out.
#[model]
pub struct SequenceStep {
    pub id: i64,
    pub sequence_id: i64,
    pub position: i32,
    pub wait_amount: i32,
    pub wait_unit: WaitUnit,
    /// The days it may go out, from 1 for Monday to 7 for Sunday. None of them means every day.
    #[default]
    pub weekdays: Json<Vec<i8>>,
    /// The hours it may go out, such as `09:00`, in the company's timezone.
    pub send_from: Option<String>,
    pub send_until: Option<String>,
    pub message_template_id: Option<i64>,
    pub template_values: TemplateValues,
    pub removed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub sequence: BelongsTo<Sequence>,
    #[belongs_to]
    pub message_template: BelongsTo<Option<MessageTemplate>>,
    #[has_many]
    pub messages: HasMany<Message>,
}

impl SequenceStep {
    /// When it may go out to someone who has waited since `since`, not counting the time the sequence was switched off.
    pub fn send_at(&self, since: Timestamp, paused_seconds: i64, timezone: &str) -> laravel::Result<Timestamp> {
        let amount = i64::from(self.wait_amount);
        let wait = match self.wait_unit {
            WaitUnit::Minutes => amount.minutes(),
            WaitUnit::Hours => amount.hours(),
            WaitUnit::Days => amount.days(),
        };
        let at = since
            .in_tz(timezone)?
            .checked_add(paused_seconds.seconds())?
            .checked_add(wait)?;

        self.next_opening(at.timestamp(), timezone)
    }

    /// The first moment from `at` on that falls on one of its days and within its hours.
    pub fn next_opening(&self, at: Timestamp, timezone: &str) -> laravel::Result<Timestamp> {
        let opens = parse_time(self.send_from.as_deref())?.unwrap_or(Time::midnight());
        let closes = parse_time(self.send_until.as_deref())?;
        let mut date = at.in_tz(timezone)?.date();

        loop {
            let opening = date.to_datetime(opens).in_tz(timezone)?.timestamp().max(at);
            let local = opening.in_tz(timezone)?;
            let is_open = local.date() == date && closes.is_none_or(|closes| local.time() < closes);
            if is_open && (self.weekdays.is_empty() || self.weekdays.contains(&date.weekday().to_monday_one_offset())) {
                return Ok(opening);
            }

            date = date.tomorrow()?;
        }
    }
}

fn parse_time(time: Option<&str>) -> laravel::Result<Option<Time>> {
    Ok(time.map(str::parse).transpose()?)
}

#[factory(SequenceStep)]
pub struct SequenceStepFactory;

impl SequenceStepFactory {
    fn definition(_: &mut Faker) -> impl IntoCreate<SequenceStep> {
        create!(SequenceStep {
            sequence: Sequence::factory(),
            position: 0,
            wait_amount: 1,
            wait_unit: WaitUnit::Days,
            message_template: MessageTemplate::factory().approved(),
            template_values: TemplateValues::from(vec!["{first_name|there}".to_owned()]),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EnrollmentStatus {
    Active,
    Finished,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    Unsubscribed,
    Rule,
    Replied,
    Removed,
}

/// One contact's way through a sequence.
#[model]
pub struct SequenceEnrollment {
    pub id: i64,
    pub sequence_id: i64,
    pub contact_id: i64,
    pub active_contact_id: Option<i64>,
    #[default]
    pub status: EnrollmentStatus,
    pub stop_reason: Option<StopReason>,
    /// The steps they are done with, in the order they got them.
    #[default]
    pub passed_step_ids: Json<Vec<i64>>,
    /// Empty when the sequence changed, until the scheduler has worked out again what comes next.
    pub next_step_id: Option<i64>,
    pub next_send_at: Option<Timestamp>,
    /// When they joined or got the last message, which is when the wait for the next one starts.
    pub waiting_since: Timestamp,
    /// The sequence's own `paused_seconds` at `waiting_since`.
    #[default]
    pub paused_seconds: i64,
    pub ended_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub sequence: BelongsTo<Sequence>,
    #[belongs_to]
    pub contact: BelongsTo<Contact>,
    #[belongs_to]
    pub next_step: BelongsTo<Option<SequenceStep>>,
}

impl SequenceEnrollment {
    pub fn in_progress() -> Condition {
        SequenceEnrollment::status.eq(EnrollmentStatus::Active)
    }

    /// The first of the current steps, in order, that comes after the last one they got and that they haven't had yet.
    /// Steps that were since removed don't count, so someone who only got those starts at the top.
    pub fn next_of<'a>(&self, steps: &'a [SequenceStep]) -> Option<&'a SequenceStep> {
        let position_of = |id: &i64| steps.iter().position(|step| step.id == *id);
        let start = self
            .passed_step_ids
            .iter()
            .rev()
            .find_map(position_of)
            .map_or(0, |last| last + 1);

        steps[start..]
            .iter()
            .find(|step| !self.passed_step_ids.contains(&step.id))
    }
}

impl SequenceRules {
    /// Whether a rule is about losing a list or tag, which only a change can tell: most contacts never had it.
    pub fn is_loss(condition: &SegmentCondition) -> bool {
        condition.field != SegmentField::Attribute && condition.operator == SegmentOperator::NotEquals
    }
}
