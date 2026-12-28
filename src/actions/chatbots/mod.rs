//! Conversations that run by themselves. `receive` brings in what contacts write, `engine` carries out the steps, and
//! the rest lets the team take over, publish, share and try out chatbots.
//!
//! Everything about one contact waits for its turn on the contact's conversation row, so lock that first, and the
//! chatbot session after it.

mod calls;
pub mod checks;
mod drafts;
pub mod engine;
pub mod rehearsal;
pub mod results;
pub mod transfer;

pub use drafts::{Saved, publish, save_draft};

use laravel::db::{self, Condition};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::actions::assignments::{self, Assignee};
use crate::jobs::{AdvanceChatbot, SendMessage};
use crate::models::{
    Answer, Chatbot, ChatbotSession, ChatbotVersion, Contact, Conversation, ConversationStatus, Direction, Message,
    MessageStatus, ReceivedContent, SessionStatus, User,
};

/// A session that should be busy is picked up again after this long, because its worker must have stopped halfway.
const BUSY_MINUTES: i64 = 2;
/// How long to leave a job that was queued to do its work before queueing another.
const QUEUED_MINUTES: i64 = 5;

/// Waits until nothing else is happening in the conversations with these contacts, and keeps it that way until the
/// transaction ends.
pub async fn hold_conversations(company_id: i64, contacts: Condition) -> laravel::Result<()> {
    Conversation::query()
        .filter(Conversation::company_id.eq(company_id))
        .has_where(Conversation::contact, contacts)
        .order_by(Conversation::id)
        .lock_for_update()
        .get()
        .await?;

    Ok(())
}

/// Lets a chatbot answer the message, and returns whether one does. `words` is what the contact wrote or chose.
/// Call it in the transaction that saves the message, so that neither exists without the other.
pub async fn receive(contact: &Contact, message: &Message, words: Option<&str>) -> laravel::Result<bool> {
    // Reactions and the like aren't meant as a message...
    if words.is_none() && message.received.is_none() {
        return Ok(false);
    }
    let Some(conversation) = locked_conversation(contact.id).await? else {
        return Ok(false);
    };
    if conversation.bots_paused_at.is_some() {
        return Ok(false);
    }

    if let Some(session) = locked_session(contact.id).await? {
        return match session.status {
            SessionStatus::Waiting => {
                let answer = answer_to(&session, message, words);
                resume_with(session, answer).await?;

                Ok(true)
            }
            SessionStatus::Running | SessionStatus::Calling => Ok(true),
            _ => Ok(false),
        };
    }

    let is_new_contact = !Message::query()
        .filter(Message::contact_id.eq(contact.id) & Message::direction.eq(Direction::Inbound))
        .filter(Message::id.ne(message.id))
        .exists()
        .await?;
    let Some(chatbot) = winner(contact.company_id, words, is_new_contact).await? else {
        return Ok(false);
    };
    let Some(version) = live_version(chatbot.id).await? else {
        return Ok(false);
    };
    start(&version, contact, None).await?;

    Ok(true)
}

/// The chatbot that answers a message when several could. See `FlowTrigger::fit` for how they compare. The oldest wins
/// when nothing else tells them apart.
pub async fn winner(company_id: i64, words: Option<&str>, is_new_contact: bool) -> laravel::Result<Option<Chatbot>> {
    let chatbots = Chatbot::query()
        .filter(Chatbot::company_id.eq(company_id))
        .filter(Chatbot::active.eq(true) & Chatbot::live_trigger.is_not_null())
        .order_by(Chatbot::id)
        .get()
        .await?;

    Ok(chatbots
        .into_iter()
        .rev()
        .filter_map(|chatbot| {
            let fit = chatbot.live_trigger.as_ref()?.fit(words, is_new_contact)?;

            Some((fit, chatbot))
        })
        .max_by_key(|(fit, _)| *fit)
        .map(|(_, chatbot)| chatbot))
}

pub async fn live_version(chatbot_id: i64) -> laravel::Result<Option<ChatbotVersion>> {
    ChatbotVersion::query()
        .filter(ChatbotVersion::chatbot_id.eq(chatbot_id))
        .order_by(ChatbotVersion::number.desc())
        .first()
        .await
}

/// The name of the chatbot that is talking to the contact now.
pub async fn answering(contact_id: i64) -> laravel::Result<Option<String>> {
    let session = ChatbotSession::query()
        .filter(ChatbotSession::active_contact_id.eq(contact_id))
        .filter(ChatbotSession::status.is_in(SessionStatus::GOING))
        .with(ChatbotSession::chatbot)
        .first()
        .await?;

    Ok(session.map(|session| session.chatbot.name.clone()))
}

/// Ends the contact's chatbot conversation, because they don't want any more messages.
pub async fn opted_out(contact: &Contact) -> laravel::Result<()> {
    db::transaction(async |_| {
        locked_conversation(contact.id).await?;
        if let Some(mut session) = locked_session(contact.id).await? {
            end(&mut session, SessionStatus::Stopped, Some("The contact unsubscribed.")).await?;
        }

        Ok(())
    })
    .await
}

/// Keeps bots out of the conversation until `resume` or `closed`, because `user` answers it. With `assign_to`, the
/// conversation goes to that person.
pub async fn take_over(conversation: &Conversation, assign_to: Option<&User>) -> laravel::Result<()> {
    db::transaction(async |_| {
        let Some(mut conversation) = locked_conversation(conversation.contact_id).await? else {
            return Ok(());
        };
        if let Some(user) = assign_to {
            let to = Assignee {
                user_id: Some(user.id),
                team_id: conversation.assigned_team_id,
            };
            assignments::assign(&mut conversation, to, Some(user)).await?;
        }
        if conversation.bots_paused_at.is_some() {
            return Ok(());
        }

        let session = locked_session(conversation.contact_id).await?;
        let has_bots = Chatbot::query()
            .filter(Chatbot::company_id.eq(conversation.company_id) & Chatbot::active.eq(true))
            .exists()
            .await?;
        if session.is_none() && !has_bots {
            return Ok(());
        }

        update!(conversation {
            bots_paused_at: laravel::now()
        })
        .await?;
        if let Some(mut session) = session {
            let status = session.status;
            update!(session {
                status: SessionStatus::Paused,
                paused_status: status,
            })
            .await?;
        }

        Ok(())
    })
    .await
}

/// Lets bots answer again. One that was interrupted goes on where it was.
pub async fn resume(conversation: &Conversation) -> laravel::Result<()> {
    db::transaction(async |_| {
        let Some(mut conversation) = locked_conversation(conversation.contact_id).await? else {
            return Ok(());
        };
        update!(conversation {
            bots_paused_at: None::<Timestamp>
        })
        .await?;

        let Some(mut session) = locked_session(conversation.contact_id).await? else {
            return Ok(());
        };
        if session.status != SessionStatus::Paused {
            return Ok(());
        }

        let status = session.paused_status.unwrap_or(SessionStatus::Running);
        let wake_at = match status {
            SessionStatus::Sleeping => session.wake_at,
            // They get the whole time again to answer...
            SessionStatus::Waiting => Some(engine::question_expires(&session).await?),
            _ => Some(laravel::now().timestamp()),
        };
        update!(session {
            status: status,
            paused_status: None::<SessionStatus>,
            wake_at: wake_at,
            queued_at: None::<Timestamp>,
        })
        .await?;

        if matches!(status, SessionStatus::Running | SessionStatus::Calling) {
            queue(&mut session).await?;
        }

        Ok(())
    })
    .await
}

/// Ends what bots were doing in a conversation that was closed, and lets them answer when the contact writes again.
pub async fn closed(contact_id: i64) -> laravel::Result<()> {
    db::transaction(async |_| {
        let Some(mut conversation) = locked_conversation(contact_id).await? else {
            return Ok(());
        };
        // The contact may have written again in the meantime...
        if conversation.status != ConversationStatus::Closed {
            return Ok(());
        }
        if conversation.bots_paused_at.is_some() {
            update!(conversation {
                bots_paused_at: None::<Timestamp>
            })
            .await?;
        }

        if let Some(mut session) = locked_session(contact_id).await? {
            let (status, reason) = match session.status {
                SessionStatus::Paused => (SessionStatus::TakenOver, None),
                _ => (SessionStatus::Stopped, Some("The conversation was closed.")),
            };
            end(&mut session, status, reason).await?;
        }

        Ok(())
    })
    .await
}

/// Queues the sessions whose pause or question has ended, or whose worker stopped halfway. Several schedulers may run it
/// at once: only one of them gets each session, and `engine::run` checks again what there is to do.
pub async fn wake_due() -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let is_due = ChatbotSession::status.is_in(SessionStatus::GOING)
        & ChatbotSession::wake_at.le(now)
        & (ChatbotSession::queued_at.is_null()
            | ChatbotSession::queued_at.lt(laravel::now().minus(QUEUED_MINUTES.minutes())));

    let sessions = ChatbotSession::query()
        .filter(is_due.clone())
        .order_by(ChatbotSession::wake_at)
        .limit(1000)
        .get()
        .await?;
    for session in sessions {
        let claimed = update!(ChatbotSession::query()
            .filter(ChatbotSession::id.eq(session.id))
            .filter(is_due.clone())
        {
            queued_at: now
        })
        .await?;

        if claimed == 1 {
            AdvanceChatbot {
                chatbot_session: session,
            }
            .dispatch()
            .await?;
        }
    }

    Ok(())
}

/// Queues bot messages again whose job was lost, such as when a server stopped. `SendMessage` sends each only once.
pub async fn send_forgotten() -> laravel::Result<()> {
    let now = laravel::now();
    let is_forgotten = Message::chatbot_session_id.is_not_null()
        & Message::status.eq(MessageStatus::Queued)
        & Message::created_at.gt(now.minus(24.hours()))
        & Message::updated_at.lt(now.minus(15.minutes()));

    for message in Message::query().filter(is_forgotten.clone()).limit(1000).get().await? {
        let claimed = update!(Message::query()
            .filter(Message::id.eq(message.id))
            .filter(is_forgotten.clone())
        {
            updated_at: now.timestamp()
        })
        .await?;

        if claimed == 1 {
            SendMessage { message }.dispatch().await?;
        }
    }

    Ok(())
}

/// Starts the published version for a contact who isn't talking to a bot. `previous` is the session that led here, whose
/// steps count as well.
async fn start(
    version: &ChatbotVersion,
    contact: &Contact,
    previous: Option<&ChatbotSession>,
) -> laravel::Result<ChatbotSession> {
    let mut session = create!(ChatbotSession {
        company_id: contact.company_id,
        chatbot_id: version.chatbot_id,
        chatbot_version_id: version.id,
        contact_id: contact.id,
        active_contact_id: contact.id,
        status: SessionStatus::Running,
        step: version.flow.start.clone(),
        last_answer: previous.and_then(|session| session.last_answer.clone()),
        steps_taken: previous.map_or(0, |session| session.steps_taken),
        prompted: previous.is_none_or(|session| session.prompted),
        wake_at: busy_until(),
    })
    .await?;
    queue(&mut session).await?;

    Ok(session)
}

async fn resume_with(mut session: ChatbotSession, answer: Answer) -> laravel::Result<()> {
    update!(session {
        status: SessionStatus::Running,
        input: answer,
        steps_taken: 0,
        prompted: true,
        wake_at: busy_until(),
    })
    .await?;

    queue(&mut session).await
}

async fn queue(session: &mut ChatbotSession) -> laravel::Result<()> {
    update!(session {
        queued_at: laravel::now()
    })
    .await?;

    AdvanceChatbot {
        chatbot_session: session.clone(),
    }
    .dispatch()
    .await?;

    Ok(())
}

async fn end(session: &mut ChatbotSession, status: SessionStatus, error: Option<&str>) -> laravel::Result<()> {
    update!(session {
        status: status,
        paused_status: None::<SessionStatus>,
        active_contact_id: None::<i64>,
        input: None::<Answer>,
        call_id: None::<String>,
        wake_at: None::<Timestamp>,
        queued_at: None::<Timestamp>,
        error: error.map(str::to_owned),
        ended_at: laravel::now(),
    })
    .await
}

/// Hands the sessions of `from` to `into`. A session that hasn't ended goes on, unless `into` has one as well.
pub async fn move_sessions(from: &Contact, into: &Contact) -> laravel::Result<()> {
    if let Some(mut session) = locked_session(from.id).await? {
        if locked_session(into.id).await?.is_some() {
            end(
                &mut session,
                SessionStatus::Stopped,
                Some("The contact was merged with another one."),
            )
            .await?;
        } else {
            update!(session {
                active_contact_id: into.id
            })
            .await?;
        }
    }

    update!(ChatbotSession::query().filter(ChatbotSession::contact_id.eq(from.id)) { contact_id: into.id }).await?;

    Ok(())
}

fn busy_until() -> Timestamp {
    laravel::now().plus(BUSY_MINUTES.minutes()).timestamp()
}

async fn locked_conversation(contact_id: i64) -> laravel::Result<Option<Conversation>> {
    Conversation::query()
        .filter(Conversation::contact_id.eq(contact_id))
        .lock_for_update()
        .first()
        .await
}

/// The contact's session that hasn't ended.
async fn locked_session(contact_id: i64) -> laravel::Result<Option<ChatbotSession>> {
    ChatbotSession::query()
        .filter(ChatbotSession::active_contact_id.eq(contact_id))
        .lock_for_update()
        .first()
        .await
}

/// Buttons stay on the contact's screen, so each carries the question that it belongs to.
fn choice_id(session_id: i64, step: &str, id: &str) -> String {
    format!("bot:{session_id}:{step}:{id}")
}

fn answer_to(session: &ChatbotSession, message: &Message, words: Option<&str>) -> Answer {
    let text = words.map(str::to_owned);
    let Some(ReceivedContent::Choice { id, .. }) = &message.received else {
        return Answer { text, choice: None };
    };
    if !id.starts_with("bot:") {
        return Answer { text, choice: None };
    }

    let of_this_question = choice_id(session.id, session.step.as_deref().unwrap_or_default(), "");
    match id.strip_prefix(&of_this_question) {
        Some(choice) => Answer {
            text,
            choice: Some(choice.to_owned()),
        },
        // An old button, which doesn't answer what was asked now...
        None => Answer::default(),
    }
}
