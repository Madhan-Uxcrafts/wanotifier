use laravel::inertia::{self, Page, props};

use crate::models::{
    Campaign, Contact, Conversation, ConversationStatus, Direction, Message, MessageStatus, MessageTemplate,
};

#[laravel::auth::page(home)]
pub async fn show() -> laravel::Result<Page> {
    let contacts = Contact::query().count().await?;
    let subscribed = Contact::query().filter(Contact::is_subscribed()).count().await?;
    let approved_templates = MessageTemplate::query()
        .filter(MessageTemplate::is_approved())
        .count()
        .await?;
    let sent = outbound_count(&[MessageStatus::Sent, MessageStatus::Delivered, MessageStatus::Read]).await?;
    let delivered = outbound_count(&[MessageStatus::Delivered, MessageStatus::Read]).await?;
    let read = outbound_count(&[MessageStatus::Read]).await?;
    let failed = outbound_count(&[MessageStatus::Failed]).await?;
    let received = Message::query()
        .filter(Message::direction.eq(Direction::Inbound))
        .count()
        .await?;

    let open_conversations = Conversation::query()
        .filter(Conversation::status.eq(ConversationStatus::Open))
        .count()
        .await?;

    let campaigns = Campaign::query()
        .with(Campaign::message_template)
        .with_count(Campaign::messages)
        .latest(Campaign::created_at)
        .limit(5)
        .get()
        .await?;

    Ok(inertia::render(
        "Dashboard",
        props! {
            stats => props! {
                contacts, subscribed, approved_templates, sent, delivered, read, failed, received, open_conversations,
            },
            campaigns,
        },
    ))
}

async fn outbound_count(statuses: &[MessageStatus]) -> laravel::Result<u64> {
    Message::query()
        .filter(Message::direction.eq(Direction::Outbound))
        .filter(Message::status.is_in(statuses.to_vec()))
        .count()
        .await
}
