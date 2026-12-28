use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{ButtonKind, ButtonPress, Direction, Message, MessageStatus, MessageTemplate};

/// The longest that reports can wait for a reply.
pub const MAX_DAYS: i64 = 30;

/// Counts an incoming message as a reply to the last template the contact got before it, and as a press on one of that
/// template's reply buttons when it says the same. Meta's updates look alike whether someone presses or types.
pub async fn record(reply: &Message) -> laravel::Result<()> {
    let Some(mut message) = Message::query()
        .filter(Message::contact_id.eq(reply.contact_id) & Message::direction.eq(Direction::Outbound))
        .filter(Message::message_template_id.is_not_null())
        .filter(Message::status.is_in([MessageStatus::Sent, MessageStatus::Delivered, MessageStatus::Read]))
        .filter(Message::reported_at.gt(reply.created_at - (MAX_DAYS * 24).hours()))
        .order_by(Message::reported_at.desc())
        .order_by(Message::id.desc())
        .first()
        .await?
    else {
        return Ok(());
    };

    if message.replied_after_seconds.is_none() {
        let sent_at = message.reported_at.unwrap_or(message.created_at);
        let seconds = reply.created_at.as_second() - sent_at.as_second();
        update!(message {
            replied_after_seconds: seconds.max(0)
        })
        .await?;
    }

    let template = match message.message_template_id {
        Some(id) => MessageTemplate::find(id).await?,
        None => None,
    };
    let is_button = template.is_some_and(|template| {
        template
            .buttons
            .iter()
            .any(|button| button.kind == ButtonKind::QuickReply && button.text == reply.body)
    });
    if is_button {
        ButtonPress::first_or_create(
            ButtonPress::message_id.eq(message.id) & ButtonPress::button.eq(&reply.body),
            create!(ButtonPress {
                company_id: message.company_id,
                ..
            }),
        )
        .await?;
    }

    Ok(())
}
