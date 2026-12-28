use laravel::db::{self, Json};
use laravel::model::create;

use crate::actions::sending_limits;
use crate::jobs::SendMessage;
use crate::models::{Contact, Direction, Message, MessageStatus, MessageTemplate, User};

#[derive(Debug, thiserror::Error)]
#[error("{contact} has no “{detail}”. Write what to say instead, such as {{{detail}|there}}.")]
pub struct MissingDetail {
    contact: String,
    detail: String,
}

/// Queues a free-form text to the contact. `user` is the team member who wrote it, or `None` for automatic replies.
pub async fn send_text(contact: &Contact, body: &str, user: Option<&User>) -> laravel::Result<Message> {
    let message = create!(Message {
        company_id: contact.company_id,
        contact: contact,
        user_id: user.map(|user| user.id),
        direction: Direction::Outbound,
        body: body,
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
/// Each param may use the contact's own details, and it fails with `MissingDetail` when the contact lacks one.
/// `user` is `None` when another system sends it through the API.
/// It counts toward the company's sending limit, and fails with `LimitReached` once that is used up.
pub async fn send_template(
    contact: &Contact,
    template: &MessageTemplate,
    params: Vec<String>,
    user: Option<&User>,
) -> laravel::Result<Message> {
    let mut contact = contact.clone();
    contact.load(Contact::custom_attributes).await?;
    if let Some(detail) = params.iter().find_map(|param| contact.missing_detail(param)) {
        return Err(MissingDetail {
            contact: contact.name.clone(),
            detail: detail.to_owned(),
        }
        .into());
    }
    let params: Vec<String> = params.iter().map(|param| contact.personalize(param)).collect();

    db::transaction(async |_| sending_limits::reserve(contact.company_id, 1).await).await?;

    let message = create!(Message {
        company_id: contact.company_id,
        contact: &contact,
        message_template: template,
        body: template.render(&params),
        template_params: Json(params),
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
