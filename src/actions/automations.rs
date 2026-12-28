use laravel::db::{self, Builder, col};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::actions::{inbox, outgoing_webhooks};
use crate::models::{
    Automation, AutomationKind, AutomationRun, Company, CompanyStatus, Contact, Conversation, ConversationStatus,
    Direction, Message, MessageContent, MessageSource, OfficeHours, OfficeState, SessionStatus,
};

/// How `webhooks` saves things that WhatsApp reports as messages although nobody wrote anything.
const NOT_WRITTEN: [&str; 2] = ["[reaction]", "[system]"];

/// What an incoming message asked for with one of the company's words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    OptOut,
    OptIn {
        confirmed: bool,
    },
    /// It isn't one of the words, or the contact was already subscribed.
    None,
}

/// Unsubscribes or re-subscribes the contact when the message is one of the company's words for it.
/// Nothing may answer the message after `Command::OptOut`.
pub async fn follow_command(contact: &mut Contact, message: &Message, words: Option<&str>) -> laravel::Result<Command> {
    let Some(words) = words else {
        return Ok(Command::None);
    };

    // Opting out goes first, should a word ever be in both lists...
    let opt_out = Automation::of(contact.company_id, AutomationKind::OptOut).await?;
    if opt_out.is_keyword(words) {
        if set_subscribed(contact, false).await? {
            confirm(&opt_out, contact, message).await?;
        }

        return Ok(Command::OptOut);
    }

    let opt_in = Automation::of(contact.company_id, AutomationKind::OptIn).await?;
    if opt_in.is_keyword(words) && set_subscribed(contact, true).await? {
        let confirmed = confirm(&opt_in, contact, message).await?;

        return Ok(Command::OptIn { confirmed });
    }

    Ok(Command::None)
}

/// Returns whether this made a difference, which is true for only one of two messages that arrive at once.
async fn set_subscribed(contact: &mut Contact, subscribed: bool) -> laravel::Result<bool> {
    let changed = outgoing_webhooks::contact_changes(contact.company_id, &[contact.id], async {
        update!(Contact::query().filter(Contact::id.eq(contact.id) & Contact::subscribed.eq(!subscribed)) {
            subscribed: subscribed
        })
        .await
    })
    .await?;
    contact.refresh().await?;

    Ok(changed > 0)
}

async fn confirm(automation: &Automation, contact: &Contact, message: &Message) -> laravel::Result<bool> {
    let company = Company::find_or_fail(contact.company_id).await?;
    let content = automation.active_content().filter(|_| !company.is_suspended());

    db::transaction(async |_| run(automation, contact, message, content).await).await?;

    Ok(content.is_some())
}

/// Sends the out-of-office message or the greeting, if one applies. Call it only when nothing else answered.
/// While the company is closed and its out-of-office message is on, nobody is greeted.
pub async fn answer(contact: &Contact, message: &Message) -> laravel::Result<()> {
    if NOT_WRITTEN.contains(&message.body.as_str()) {
        return Ok(());
    }

    let out_of_office = Automation::of(contact.company_id, AutomationKind::OutOfOffice).await?;
    if out_of_office.active_content().is_some()
        && let OfficeState::Closed { since } = office_state(contact.company_id).await?
    {
        return answer_once_since(since, &out_of_office, contact, message).await;
    }

    let greeting = Automation::of(contact.company_id, AutomationKind::Greeting).await?;
    if greeting.active_content().is_none() {
        return Ok(());
    }

    let quiet_since = greeting
        .quiet_days
        .map(|days| laravel::now().timestamp() - (i64::from(days) * 24).hours());
    let previous = Message::query()
        .filter(Message::contact_id.eq(contact.id) & Message::id.lt(message.id))
        .filter(was_written())
        .order_by(Message::id.desc())
        .first()
        .await?;
    let is_new = previous.is_none_or(|previous| quiet_since.is_some_and(|since| previous.created_at < since));
    if is_new {
        answer_once_since(quiet_since, &greeting, contact, message).await?;
    }

    Ok(())
}

async fn office_state(company_id: i64) -> laravel::Result<OfficeState> {
    let company = Company::find_or_fail(company_id).await?;

    OfficeHours::of(&company)
        .await?
        .state_at(laravel::now().timestamp(), &company.timezone)
}

/// Runs the automation unless it already ran for the contact since that time, or ever without one.
async fn answer_once_since(
    since: Option<Timestamp>,
    automation: &Automation,
    contact: &Contact,
    message: &Message,
) -> laravel::Result<()> {
    db::transaction(async |_| {
        let Some(contact) = lock_subscribed(contact.id).await? else {
            return Ok(());
        };
        let has_run = AutomationRun::query()
            .filter(AutomationRun::automation_id.eq(automation.id) & AutomationRun::contact_id.eq(contact.id))
            .when(since.is_some(), |runs| {
                runs.filter(AutomationRun::created_at.ge(since.unwrap_or_default()))
            })
            .exists()
            .await?;
        if has_run {
            return Ok(());
        }

        run(automation, &contact, message, automation.active_content()).await
    })
    .await
}

/// Makes others who want to answer the same contact wait, so that they see what was sent in the meantime.
async fn lock_subscribed(contact_id: i64) -> laravel::Result<Option<Contact>> {
    Contact::query()
        .filter(Contact::id.eq(contact_id) & Contact::is_subscribed())
        .lock_for_update()
        .first()
        .await
}

/// Call it in a transaction, so that the message is only sent once its run is saved.
async fn run(
    automation: &Automation,
    contact: &Contact,
    incoming: &Message,
    content: Option<&MessageContent>,
) -> laravel::Result<()> {
    let message = match content {
        Some(content) => Some(inbox::send_content(contact, content.clone(), MessageSource::Automation).await?),
        None => None,
    };

    create!(AutomationRun {
        company_id: contact.company_id,
        automation: automation,
        contact: contact,
        incoming_message_id: incoming.id,
        message_id: message.map(|message| message.id),
    })
    .await?;

    Ok(())
}

/// Answers everyone who has waited too long for the team. Safe to run at the same time in several processes, as
/// `answer_waiting` checks again once it has locked the contact.
pub async fn send_slow_replies() -> laravel::Result<()> {
    let automations = Automation::query()
        .with(Automation::company)
        .filter(Automation::kind.eq(AutomationKind::SlowReply) & Automation::active_since.is_not_null())
        .has_where(Automation::company, Company::status.eq(CompanyStatus::Active))
        .order_by(Automation::id)
        .get()
        .await?;

    for automation in automations {
        // One company's problem must not hold up the others...
        if let Err(error) = send_slow_replies_of(&automation).await {
            laravel::report(error);
        }
    }

    Ok(())
}

async fn send_slow_replies_of(automation: &Automation) -> laravel::Result<()> {
    let waiting_since = laravel::now().timestamp() - i64::from(automation.wait_minutes.unwrap_or_default()).minutes();

    // The wait starts again at opening time, so that the team gets a chance to answer last night's messages...
    if automation.during_office_hours {
        match office_state(automation.company_id).await? {
            OfficeState::Open { since } if since <= waiting_since => {}
            _ => return Ok(()),
        }
    }

    let mut contact_ids = waiting(automation, waiting_since).pluck(Message::contact_id).await?;
    contact_ids.sort_unstable();
    contact_ids.dedup();

    for contact_id in contact_ids {
        if let Err(error) = answer_waiting(automation, contact_id, waiting_since).await {
            laravel::report(error);
        }
    }

    Ok(())
}

async fn answer_waiting(automation: &Automation, contact_id: i64, since: Timestamp) -> laravel::Result<()> {
    db::transaction(async |_| {
        let Some(contact) = lock_subscribed(contact_id).await? else {
            return Ok(());
        };
        let Some(message) = waiting(automation, since)
            .filter(Message::contact_id.eq(contact_id))
            .order_by(Message::id)
            .first()
            .await?
        else {
            return Ok(());
        };

        run(automation, &contact, &message, automation.active_content()).await
    })
    .await
}

/// Messages from before `since` that neither the team nor an earlier slow reply has answered. Automatic answers have no
/// user, and so don't count, except a chatbot's. Closing a conversation does, and so does WhatsApp's 24-hour window.
fn waiting(automation: &Automation, since: Timestamp) -> Builder<Message> {
    let team_answers = db::table("messages as answers")
        .filter(col("answers.contact_id").eq(col("messages.contact_id")))
        .filter(col("answers.id").gt(col("messages.id")))
        .filter(col("answers.user_id").is_not_null());
    let slow_replies = db::table("automation_runs")
        .filter(col("automation_runs.automation_id").eq(automation.id))
        .filter(col("automation_runs.contact_id").eq(col("messages.contact_id")))
        .filter(col("automation_runs.message_id").gt(col("messages.id")));
    let commands = db::table("automation_runs")
        .join(
            "automations",
            col("automations.id").eq(col("automation_runs.automation_id")),
        )
        .filter(col("automation_runs.incoming_message_id").eq(col("messages.id")))
        .filter(col("automations.kind").is_in(["opt_out", "opt_in"]));

    // While a bot talks to them, or once it has finished, they aren't waiting for anyone. After it hands over, the team
    // gets the whole time to answer...
    let cared_for_by_bot = db::table("chatbot_sessions")
        .filter(col("chatbot_sessions.contact_id").eq(col("messages.contact_id")))
        .filter(
            col("chatbot_sessions.status").is_in(SessionStatus::GOING)
                | col("chatbot_sessions.ended_at").gt(since)
                | (col("chatbot_sessions.status").eq(SessionStatus::Finished)
                    & col("chatbot_sessions.ended_at").ge(col("messages.created_at"))),
        );

    let reachable = Conversation::status.eq(ConversationStatus::Open)
        & Conversation::last_inbound_at.gt(laravel::now().timestamp() - 24.hours());

    Message::query()
        .filter(Message::company_id.eq(automation.company_id))
        .filter(was_written())
        .filter(Message::created_at.le(since))
        .filter(Message::created_at.ge(automation.active_since.unwrap_or(Timestamp::MAX)))
        .has_where(
            Message::contact,
            Contact::is_subscribed() & Contact::conversation.exists_where(reachable),
        )
        .filter(!db::exists(team_answers))
        .filter(!db::exists(slow_replies))
        .filter(!db::exists(commands))
        .filter(!db::exists(cared_for_by_bot))
}

fn was_written() -> db::Condition {
    Message::direction.eq(Direction::Inbound) & Message::body.is_not_in(NOT_WRITTEN)
}

/// Why an automation's message that waited in the queue may no longer be sent.
pub async fn reason_to_skip(message: &Message, contact: &Contact) -> laravel::Result<Option<&'static str>> {
    // Automations never send templates, so broadcasts don't need the queries below...
    if message.user_id.is_some() || message.message_template_id.is_some() {
        return Ok(None);
    }
    let Some(run) = AutomationRun::first_where(AutomationRun::message_id.eq(message.id)).await? else {
        return Ok(None);
    };

    let automation = Automation::find_or_fail(run.automation_id).await?;
    if !contact.subscribed && automation.kind != AutomationKind::OptOut {
        return Ok(Some("This contact opted out before the message reached them."));
    }

    let conversation = Conversation::first_where(Conversation::contact_id.eq(contact.id)).await?;
    let is_reachable = conversation.is_some_and(|conversation| conversation.can_send_text());

    Ok((!is_reachable).then_some("More than 24 hours passed since this contact last wrote."))
}
