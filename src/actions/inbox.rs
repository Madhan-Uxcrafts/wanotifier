use laravel::db::{self, Json};
use laravel::model::create;

use crate::actions::sending_limits;
use crate::jobs::SendMessage;
use crate::models::{
    Contact, Direction, Message, MessageContent, MessageStatus, MessageTemplate, TemplateValues, User,
};

/// Queues a free-form text to the contact. `user` is the team member who wrote it, or `None` for automatic replies.
pub async fn send_text(contact: &Contact, body: &str, user: Option<&User>) -> laravel::Result<Message> {
    send_content(contact, MessageContent::text(body), user).await
}

/// Queues any free-form content to the contact. Check it with `MessageContent::validate` first.
pub async fn send_content(contact: &Contact, content: MessageContent, user: Option<&User>) -> laravel::Result<Message> {
    let body = content.summary();
    let content = (!matches!(content, MessageContent::Text { .. })).then_some(content);

    let message = create!(Message {
        company_id: contact.company_id,
        contact: contact,
        user_id: user.map(|user| user.id),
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
/// It counts toward the company's sending limit, and fails with `LimitReached` once that is used up.
pub async fn send_template(
    contact: &Contact,
    template: &MessageTemplate,
    values: impl Into<TemplateValues>,
    user: Option<&User>,
) -> laravel::Result<Message> {
    let values = values.into();
    db::transaction(async |_| sending_limits::reserve(contact.company_id, 1).await).await?;

    let message = create!(Message {
        company_id: contact.company_id,
        contact: contact,
        message_template: template,
        body: template.render(&values.body_params),
        template_params: Json(values.body_params),
        template_header_media_id: values.header_media_id.or(template.header_media_id),
        template_button_params: Json(values.button_params),
        user_id: user.map(|user| user.id),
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
