use laravel::db::{self, Json};
use laravel::model::{create, update};

use crate::actions::{assignments, contacts, outgoing_webhooks, sending_limits};
use crate::jobs::SendMessage;
use crate::models::{
    Arrival, Contact, ContactList, Conversation, Direction, InboxSetting, Message, MessageContent, MessageSource,
    MessageStatus, MessageTemplate, TemplateValues, User,
};

#[derive(Debug, thiserror::Error)]
#[error("{contact} has no “{detail}”. Write what to say instead, such as {{{detail}|there}}.")]
pub struct MissingDetail {
    contact: String,
    detail: String,
}

/// Shows the contact's new message in the inbox, and does what the company's inbox settings say for a chat that starts.
/// The message counts as received even if that fails.
pub async fn receive(contact: &Contact) -> laravel::Result<Conversation> {
    let (mut conversation, arrival) = Box::pin(Conversation::record_inbound(contact)).await?;
    if arrival == Arrival::Ongoing {
        return Ok(conversation);
    }

    let settings = InboxSetting::of(contact.company_id).await?;
    if settings.saves_new_contacts
        && arrival == Arrival::New
        && !contact.saved
        && let Err(error) = db::transaction(async |_| Box::pin(save(contact)).await).await
    {
        laravel::report(error);
    }
    if let Err(error) = Box::pin(assignments::assign_next(&mut conversation, &settings)).await {
        laravel::report(error);
    }

    Ok(conversation)
}

async fn save(contact: &Contact) -> laravel::Result<()> {
    outgoing_webhooks::contact_changes(contact.company_id, &[contact.id], async {
        update!(Contact::query().filter(Contact::id.eq(contact.id)) { saved: true }).await?;
        let list = ContactList::default_for(contact.company_id).await?;
        contacts::add_to_lists(&[contact.id], &[list.id]).await?;

        Ok(())
    })
    .await
}

/// Who or what sends a message: the team member who wrote it, `None` for auto-replies, or another `MessageSource`.
pub struct Sender {
    user_id: Option<u64>,
    source: MessageSource,
}

impl From<Option<&User>> for Sender {
    fn from(user: Option<&User>) -> Self {
        Sender {
            user_id: user.map(|user| user.id),
            source: match user {
                Some(_) => MessageSource::Inbox,
                None => MessageSource::AutoReply,
            },
        }
    }
}

impl From<MessageSource> for Sender {
    fn from(source: MessageSource) -> Self {
        Sender { user_id: None, source }
    }
}

/// Queues a free-form text to the contact.
pub async fn send_text(contact: &Contact, body: &str, sender: impl Into<Sender>) -> laravel::Result<Message> {
    send_content(contact, MessageContent::text(body), sender).await
}

/// Queues any free-form content to the contact. Check it with `MessageContent::validate` first.
pub async fn send_content(
    contact: &Contact,
    content: MessageContent,
    sender: impl Into<Sender>,
) -> laravel::Result<Message> {
    let sender = sender.into();
    let body = content.summary();
    let content = (!matches!(content, MessageContent::Text { .. })).then_some(content);

    let message = create!(Message {
        company_id: contact.company_id,
        contact: contact,
        user_id: sender.user_id,
        source: sender.source,
        direction: Direction::Outbound,
        body: body,
        content: content,
        status: MessageStatus::Queued,
    })
    .await?;

    SendMessage {
        message: message.clone(),
    }
    .dispatch()
    .await?;

    Ok(message)
}

/// Queues an approved template to the contact, which works even after the 24-hour reply window has closed.
/// `values` may be just the body's variables. Check them with `templates::check_values` first.
/// Each value may use the contact's own details, and it fails with `MissingDetail` when the contact lacks one.
/// It counts toward the company's sending limit, and fails with `LimitReached` once that is used up.
pub async fn send_template(
    contact: &Contact,
    template: &MessageTemplate,
    values: impl Into<TemplateValues>,
    sender: impl Into<Sender>,
) -> laravel::Result<Message> {
    let sender = sender.into();
    let mut values = values.into();
    let mut contact = contact.clone();
    contact.load(Contact::custom_attributes).await?;
    let mut texts = values.body_params.iter().chain(&values.button_params);
    if let Some(detail) = texts.find_map(|text| contact.missing_detail(text)) {
        return Err(MissingDetail {
            contact: contact.name.clone(),
            detail: detail.to_owned(),
        }
        .into());
    }
    values.body_params = contact.personalize_all(&values.body_params);
    values.button_params = contact.personalize_all(&values.button_params);

    db::transaction(async |_| sending_limits::reserve(contact.company_id, 1).await).await?;

    let message = create!(Message {
        company_id: contact.company_id,
        contact: &contact,
        message_template: template,
        body: template.render(&values.body_params),
        template_params: Json(values.body_params),
        template_header_media_id: values.header_media_id.or(template.header_media_id),
        template_button_params: Json(values.button_params),
        user_id: sender.user_id,
        source: sender.source,
        direction: Direction::Outbound,
        status: MessageStatus::Queued,
    })
    .await?;

    SendMessage {
        message: message.clone(),
    }
    .dispatch()
    .await?;

    Ok(message)
}
