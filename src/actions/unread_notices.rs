use laravel::db::{self, Condition, col, values};
use laravel::mail;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::http::handlers::{chat_notifications, conversations};
use crate::mail::{UnreadChat, UnreadChats};
use crate::models::{Company, Conversation, ConversationStatus, Direction, User};

/// An email lists at most this many chats, and counts the others.
const LISTED: usize = 20;

struct Unread {
    conversation: Conversation,
    messages: i64,
    latest_message_id: i64,
}

/// Emails every member who asked for it about the chats that have been unread for as long as they chose.
pub async fn send_due() -> laravel::Result<()> {
    let members: Vec<(i64, u64)> = db::table("memberships")
        .filter(col("unread_email_minutes").is_not_null())
        .select(["company_id", "user_id"])
        .order_by("company_id")
        .order_by("user_id")
        .get()
        .await?;

    for (company_id, user_id) in members {
        if let Err(error) = notify(company_id, user_id).await {
            laravel::report(error);
        }
    }

    Ok(())
}

async fn notify(company_id: i64, user_id: u64) -> laravel::Result<()> {
    let company = Company::find_or_fail(company_id).await?;
    let user = User::find_or_fail(user_id).await?;
    if company.is_suspended() || user.email_verified_at.is_none() {
        return Ok(());
    }

    db::transaction(async |_| {
        // Two schedulers that run at once wait here, and the second then finds nothing new...
        let locked: Option<u64> = db::table("memberships")
            .filter(col("company_id").eq(company_id) & col("user_id").eq(user_id))
            .lock_for_update()
            .value("user_id")
            .await?;
        if locked.is_none() {
            return Ok(());
        }
        let member = company.users().joined().find_or_fail(user_id).await?;
        let Some(minutes) = member.join.unread_email_minutes else {
            return Ok(());
        };

        let visible = Conversation::visible_with(member.join.visible_chats(), user_id);
        let unread = unread_for(&company, user_id, visible, i64::from(minutes)).await?;
        if unread.is_empty() {
            return Ok(());
        }
        remember(&unread, user_id).await?;

        let mut chats = Vec::new();
        for item in unread.iter().take(LISTED) {
            chats.push(UnreadChat {
                name: item.conversation.contact.name.clone(),
                messages: item.messages,
                url: route!(conversations::show, &company, &item.conversation)?,
            });
        }
        mail::to(&user)
            .queue(UnreadChats {
                company: company.name.clone(),
                more: unread.len() - chats.len(),
                chats,
                url: route!(conversations::index, &company)?,
                settings_url: route!(chat_notifications::edit, &company)?,
            })
            .await?;

        Ok(())
    })
    .await
}

/// The unread chats with a message that has waited long enough and that no earlier email was about, longest wait first.
async fn unread_for(company: &Company, user_id: u64, visible: Condition, minutes: i64) -> laravel::Result<Vec<Unread>> {
    let cutoff: Timestamp = laravel::now().timestamp() - minutes.minutes();
    let waiting = db::table("messages")
        .filter(is_unread_message())
        .filter(col("messages.created_at").le(cutoff))
        .filter(!db::exists(db::table("unread_notices").filter(
            col("unread_notices.conversation_id").eq(col("conversations.id"))
                & col("unread_notices.user_id").eq(user_id)
                & col("unread_notices.message_id").ge(col("messages.id")),
        )));
    let conversations = company
        .conversations()
        .filter(Conversation::status.eq(ConversationStatus::Open) & Conversation::unread.eq(true))
        .filter(visible)
        .filter(db::exists(waiting))
        .with(Conversation::contact)
        .order_by(Conversation::last_message_at)
        .order_by(Conversation::id)
        .get()
        .await?;

    let mut unread = Vec::with_capacity(conversations.len());
    // SQLite caps the number of bound values in one statement...
    for chunk in conversations.chunks(500) {
        let ids: Vec<i64> = chunk.iter().map(|conversation| conversation.id).collect();
        let counts: std::collections::HashMap<i64, (i64, i64)> = db::table("conversations")
            .join("messages", is_unread_message())
            .filter(col("conversations.id").is_in(&ids))
            .group_by(["conversations.id"])
            .select((
                "conversations.id",
                col("messages.id").count().alias("messages"),
                col("messages.id").max().alias("latest"),
            ))
            .get::<(i64, i64, i64)>()
            .await?
            .into_iter()
            .map(|(id, messages, latest)| (id, (messages, latest)))
            .collect();

        for conversation in chunk {
            if let Some((messages, latest_message_id)) = counts.get(&conversation.id) {
                unread.push(Unread {
                    conversation: conversation.clone(),
                    messages: *messages,
                    latest_message_id: *latest_message_id,
                });
            }
        }
    }

    Ok(unread)
}

fn is_unread_message() -> Condition {
    col("messages.contact_id").eq(col("conversations.contact_id"))
        & col("messages.direction").eq(Direction::Inbound)
        & (col("conversations.read_at").is_null() | col("messages.created_at").ge(col("conversations.read_at")))
}

async fn remember(unread: &[Unread], user_id: u64) -> laravel::Result<()> {
    let now = laravel::now().timestamp();

    for chunk in unread.chunks(500) {
        let rows: Vec<_> = chunk
            .iter()
            .map(|item| {
                values! {
                    conversation_id: item.conversation.id,
                    user_id: user_id,
                    message_id: item.latest_message_id,
                    created_at: now,
                    updated_at: now,
                }
            })
            .collect();
        db::table("unread_notices")
            .upsert(rows, ["conversation_id", "user_id"], ["message_id", "updated_at"])
            .await?;
    }

    Ok(())
}
