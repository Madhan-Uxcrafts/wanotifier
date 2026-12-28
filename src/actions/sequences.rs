use std::collections::HashSet;

use laravel::db::{self, Builder};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::actions::campaign_results::record_failure;
use crate::actions::templates;
use crate::http::resources::ContactResource;
use crate::models::{
    Company, Contact, Direction, EnrollmentStatus, Message, MessageStatus, MessageTemplate, Sequence,
    SequenceEnrollment, SequenceStep, StopReason, TemplateStatus,
};

/// SQLite caps the number of bound values in one statement.
const CHUNK: usize = 500;

#[derive(Debug, thiserror::Error)]
#[error("Message {position} can't be sent: {problem}")]
pub struct NotReady {
    position: usize,
    problem: &'static str,
}

/// The company's sequences that a change to a contact can matter to. Those that are switched off let nobody join, but
/// people still leave them.
pub async fn affected(company_id: i64) -> laravel::Result<Vec<Sequence>> {
    Sequence::query()
        .filter(Sequence::company_id.eq(company_id))
        .filter(
            Sequence::active.eq(true) | Sequence::sequence_enrollments.exists_where(SequenceEnrollment::in_progress()),
        )
        .order_by(Sequence::id)
        .get()
        .await
}

/// Lets contacts join and leave the sequences after a change. Call it in the transaction of the change, with the
/// contacts as they were before it, sorted by ID. Contacts that aren't in `before` are new.
pub async fn react(
    sequences: &[Sequence],
    before: &[ContactResource],
    after: &[ContactResource],
) -> laravel::Result<()> {
    for sequence in sequences {
        let (mut unsubscribed, mut leaving, mut joining) = (Vec::new(), Vec::new(), Vec::new());

        for contact in after {
            let earlier = before
                .binary_search_by_key(&contact.id, |before| before.id)
                .ok()
                .map(|index| &before[index]);

            if !contact.is_subscribed() {
                unsubscribed.push(contact.id);
            } else if sequence.stop_rules.triggered(earlier, contact) {
                leaving.push(contact.id);
            } else if sequence.active
                && sequence.start_rules.triggered(earlier, contact)
                && !sequence.stop_rules.already_true(contact)
            {
                joining.push(contact.id);
            }
        }

        stop_contacts(sequence, &unsubscribed, StopReason::Unsubscribed).await?;
        stop_contacts(sequence, &leaving, StopReason::Rule).await?;
        enroll(sequence, &joining).await?;
    }

    Ok(())
}

/// Runs a chunk of an import, which returns the contacts it saved, and lets them join and leave sequences like any
/// other change does. It looks at the whole chunk at once, so it adds a few queries to the hundreds of the chunk itself.
pub async fn import(
    company_id: i64,
    phones: &[String],
    save: impl Future<Output = laravel::Result<Vec<i64>>>,
) -> laravel::Result<()> {
    let sequences = affected(company_id).await?;
    if sequences.is_empty() {
        save.await?;
        return Ok(());
    }

    let existing = Contact::query()
        .filter(Contact::company_id.eq(company_id) & Contact::phone.is_in(phones))
        .pluck(Contact::id)
        .await?;
    let mut before = ContactResource::find_many(&existing).await?;
    before.sort_unstable_by_key(|contact| contact.id);
    let mut saved = save.await?;
    saved.sort_unstable();
    saved.dedup();
    let after = ContactResource::find_many(&saved).await?;

    react(&sequences, &before, &after).await
}

/// Ends the sequences that stop when the contact writes back.
pub async fn contact_replied(contact: &Contact) -> laravel::Result<()> {
    let replied = SequenceEnrollment::query()
        .filter(SequenceEnrollment::contact_id.eq(contact.id))
        .has_where(SequenceEnrollment::sequence, Sequence::stop_on_reply.eq(true));

    stop(replied, StopReason::Replied).await?;

    Ok(())
}

/// Stops those of the enrollments that are in progress, and returns how many there were.
pub async fn stop(enrollments: Builder<SequenceEnrollment>, reason: StopReason) -> laravel::Result<u64> {
    update!(enrollments.filter(SequenceEnrollment::in_progress()) {
        status: EnrollmentStatus::Stopped,
        stop_reason: reason,
        active_contact_id: None::<i64>,
        next_step_id: None::<i64>,
        next_send_at: None::<Timestamp>,
        ended_at: laravel::now(),
    })
    .await
}

/// Hands the enrollments of `from` to `into`, who can't be in the same sequence twice at once.
pub async fn move_enrollments(from: &Contact, into: &Contact) -> laravel::Result<()> {
    let of = |contact: &Contact| SequenceEnrollment::query().filter(SequenceEnrollment::contact_id.eq(contact.id));

    let current = of(into)
        .filter(SequenceEnrollment::in_progress())
        .pluck(SequenceEnrollment::sequence_id)
        .await?;
    stop(
        of(from).filter(SequenceEnrollment::sequence_id.is_in(current)),
        StopReason::Removed,
    )
    .await?;
    update!(of(from).filter(SequenceEnrollment::in_progress()) { active_contact_id: into.id }).await?;
    update!(of(from) { contact_id: into.id }).await?;

    Ok(())
}

async fn stop_contacts(sequence: &Sequence, contact_ids: &[i64], reason: StopReason) -> laravel::Result<()> {
    for ids in contact_ids.chunks(CHUNK) {
        stop(
            sequence
                .sequence_enrollments()
                .filter(SequenceEnrollment::contact_id.is_in(ids)),
            reason,
        )
        .await?;
    }

    Ok(())
}

/// Adds the contacts, except those who are in the sequence now, or who were before when it can't be joined again.
pub async fn enroll(sequence: &Sequence, contact_ids: &[i64]) -> laravel::Result<u64> {
    if contact_ids.is_empty() {
        return Ok(0);
    }
    let Some(first) = current_steps(sequence).await?.into_iter().next() else {
        return Ok(0);
    };
    let company = Company::find_or_fail(sequence.company_id).await?;
    let now = laravel::now().timestamp();
    let next_send_at = first.send_at(now, 0, &company.timezone)?;
    let mut added = 0;

    for ids in contact_ids.chunks(CHUNK) {
        let earlier: HashSet<i64> = sequence
            .sequence_enrollments()
            .filter(SequenceEnrollment::contact_id.is_in(ids))
            .when(sequence.can_rejoin, |enrollments| {
                enrollments.filter(SequenceEnrollment::in_progress())
            })
            .pluck(SequenceEnrollment::contact_id)
            .await?
            .into_iter()
            .collect();
        let rows: Vec<_> = ids
            .iter()
            .filter(|id| !earlier.contains(id))
            .map(|id| {
                db::values! {
                    sequence_id: sequence.id,
                    contact_id: *id,
                    active_contact_id: *id,
                    next_step_id: first.id,
                    next_send_at: next_send_at,
                    waiting_since: now,
                    paused_seconds: sequence.paused_seconds,
                    created_at: now,
                    updated_at: now,
                }
            })
            .collect();
        if !rows.is_empty() {
            // Two changes at once can both add someone, and the unique index lets only one of them...
            added += db::table("sequence_enrollments").insert_or_ignore(rows).await?;
        }
    }

    Ok(added)
}

/// The contacts who already meet the start rules and could be added now.
pub fn waiting_outside(sequence: &Sequence) -> Builder<Contact> {
    let mut earlier = SequenceEnrollment::sequence_id.eq(sequence.id);
    if sequence.can_rejoin {
        earlier &= SequenceEnrollment::in_progress();
    }

    Contact::query()
        .filter(Contact::company_id.eq(sequence.company_id))
        .filter(Contact::is_subscribed())
        .filter(sequence.start_rules.is_already_true())
        .filter(!sequence.stop_rules.is_already_true())
        .doesnt_have_where(Contact::sequence_enrollments, earlier)
}

/// The steps that messages are sent for, in order, with their templates.
pub async fn current_steps(sequence: &Sequence) -> laravel::Result<Vec<SequenceStep>> {
    sequence
        .current_steps()
        .with(SequenceStep::message_template)
        .order_by(SequenceStep::position)
        .order_by(SequenceStep::id)
        .get()
        .await
}

/// Why a step can't be sent to anyone now. Its `message_template` must be loaded.
pub async fn problem(step: &SequenceStep) -> laravel::Result<Option<&'static str>> {
    let template: Option<&MessageTemplate> = step.message_template.as_ref();

    Ok(match template {
        None => Some("its template was deleted."),
        Some(template) if template.status != TemplateStatus::Approved => Some("WhatsApp hasn't approved its template."),
        Some(template) if templates::check_values(template, &step.template_values).await.is_err() => {
            Some("its template has changed and needs other values.")
        }
        Some(_) => None,
    })
}

/// Switches the sequence on. Everyone in it waits as long as they still had to when it was switched off.
/// Fails with `NotReady` when a step can't be sent.
pub async fn activate(sequence: &Sequence) -> laravel::Result<()> {
    for (index, step) in current_steps(sequence).await?.iter().enumerate() {
        if let Some(problem) = problem(step).await? {
            return Err(NotReady {
                position: index + 1,
                problem,
            }
            .into());
        }
    }

    change(sequence, async |mut sequence| {
        if sequence.active {
            return Ok(());
        }
        let paused = match sequence.paused_at {
            Some(since) => laravel::now().timestamp().duration_since(since).as_secs(),
            None => 0,
        };

        update!(sequence {
            active: true,
            paused_at: None::<Timestamp>,
            paused_seconds += paused,
        })
        .await?;

        Ok(())
    })
    .await
}

/// Switches the sequence off, which holds everyone where they are.
pub async fn pause(sequence: &Sequence) -> laravel::Result<()> {
    change(sequence, async |mut sequence| {
        if sequence.active {
            update!(sequence {
                active: false,
                paused_at: laravel::now()
            })
            .await?;
        }

        Ok(())
    })
    .await
}

/// Changes the sequence while nothing is sent for it, and has the scheduler work out again what comes next for everyone
/// in it.
pub async fn change(
    sequence: &Sequence,
    change: impl AsyncFnOnce(Sequence) -> laravel::Result<()>,
) -> laravel::Result<()> {
    db::transaction(async |_| {
        // The scheduler sends a company's messages while it holds this lock...
        lock_company(sequence.company_id).await?;
        plan_again(sequence.sequence_enrollments()).await?;

        change(Sequence::find_or_fail(sequence.id).await?).await
    })
    .await
}

/// Works out again when everyone's next message goes out, such as after the company's timezone changed.
pub async fn plan_company_again(company_id: i64) -> laravel::Result<()> {
    let enrollments =
        SequenceEnrollment::query().has_where(SequenceEnrollment::sequence, Sequence::company_id.eq(company_id));

    plan_again(enrollments).await
}

async fn plan_again(enrollments: Builder<SequenceEnrollment>) -> laravel::Result<()> {
    update!(enrollments.filter(SequenceEnrollment::in_progress()) {
        next_step_id: None::<i64>,
        next_send_at: None::<Timestamp>,
    })
    .await?;

    Ok(())
}

pub(super) async fn lock_company(company_id: i64) -> laravel::Result<Company> {
    Company::lock(company_id).await
}

/// Deletes the sequence, and doesn't send the messages that still wait on the queue.
pub async fn delete(sequence: Sequence) -> laravel::Result<()> {
    db::transaction(async |_| {
        lock_company(sequence.company_id).await?;
        let queued = Message::query()
            .has_where(Message::sequence_step, SequenceStep::sequence_id.eq(sequence.id))
            .filter(Message::status.eq(MessageStatus::Queued))
            .get()
            .await?;
        for mut message in queued {
            record_failure(
                &mut message,
                Some("The sequence was deleted before the message went out.".to_owned()),
                None,
            )
            .await?;
        }
        sequence.delete().await?;

        Ok(())
    })
    .await
}

/// Whether the contact was taken out of the step's sequence after its message was put on the queue.
pub async fn has_left(message: &Message) -> laravel::Result<bool> {
    let latest = SequenceEnrollment::query()
        .filter(SequenceEnrollment::contact_id.eq(message.contact_id))
        .has_where(
            SequenceEnrollment::sequence,
            Sequence::sequence_steps.exists_where(SequenceStep::id.eq(message.sequence_step_id.unwrap_or_default())),
        )
        .order_by(SequenceEnrollment::id.desc())
        .first()
        .await?;

    Ok(latest.is_some_and(|latest| latest.status == EnrollmentStatus::Stopped))
}

/// When each of these contacts last wrote to the company.
pub(super) async fn last_replies(contact_ids: &[i64]) -> laravel::Result<Vec<(i64, Timestamp)>> {
    db::table("messages")
        .select(("contact_id", db::col("created_at").max().alias("replied_at")))
        .filter(db::col("contact_id").is_in(contact_ids))
        .filter(db::col("direction").eq(Direction::Inbound))
        .group_by(["contact_id"])
        .get()
        .await
}
