use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};

use crate::models::{
    Campaign, Company, Contact, Conversation, ConversationStatus, Direction, Message, MessageStatus, MessageTemplate,
    User,
};

pub async fn show(company: Company, user: Authenticated<User>) -> laravel::Result<Page> {
    let contacts = company.contacts().count().await?;
    let subscribed = company.contacts().filter(Contact::is_subscribed()).count().await?;
    let approved_templates = company
        .message_templates()
        .filter(MessageTemplate::is_approved())
        .count()
        .await?;
    let sent = outbound_count(
        &company,
        &[MessageStatus::Sent, MessageStatus::Delivered, MessageStatus::Read],
    )
    .await?;
    let delivered = outbound_count(&company, &[MessageStatus::Delivered, MessageStatus::Read]).await?;
    let read = outbound_count(&company, &[MessageStatus::Read]).await?;
    let failed = outbound_count(&company, &[MessageStatus::Failed]).await?;
    let received = company
        .messages()
        .filter(Message::direction.eq(Direction::Inbound))
        .count()
        .await?;

    let open_conversations = company
        .conversations()
        .filter(Conversation::status.eq(ConversationStatus::Open))
        .filter(Conversation::visible_to(&user, company.id).await?)
        .count()
        .await?;

    let campaigns = company
        .campaigns()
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

async fn outbound_count(company: &Company, statuses: &[MessageStatus]) -> laravel::Result<u64> {
    company
        .messages()
        .filter(Message::direction.eq(Direction::Outbound))
        .filter(Message::status.is_in(statuses.to_vec()))
        .count()
        .await
}
