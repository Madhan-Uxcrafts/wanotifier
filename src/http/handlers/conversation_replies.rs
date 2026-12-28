use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::inbox::{self, MissingDetail};
use crate::actions::sending_limits::LimitReached;
use crate::http::handlers::conversations;
use crate::models::{Company, Contact, Conversation, MessageTemplate, TemplateStatus, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Reply {
    #[validate(max_length(4096))]
    body: Option<String>,
    #[validate(exists(MessageTemplate::id, filter = MessageTemplate::company_id.eq(route::<Company>())))]
    message_template_id: Option<i64>,
    #[serde(default)]
    #[validate(max_items(20), each(required, max_length(1024)))]
    body_params: Vec<String>,
}

pub async fn store(
    company: Company,
    user: Authenticated<User>,
    mut conversation: Conversation,
    Valid(input): Valid<Reply>,
) -> laravel::Result<Redirect> {
    let contact = Contact::find_or_fail(conversation.contact_id).await?;

    match input.message_template_id {
        Some(template_id) => {
            let template = approved_template(contact.company_id, template_id, &input.body_params).await?;

            send_template(&contact, &template, input.body_params, &user).await?;
        }
        None => {
            let body = input.body.as_deref().map(str::trim).unwrap_or_default();
            if body.is_empty() {
                invalid!(body => "Write a message to send.");
            }
            if !conversation.can_send_text() {
                invalid!(body => "It's been more than 24 hours since this contact last wrote, so WhatsApp only allows a template now.");
            }

            inbox::send_text(&contact, body, Some(&*user)).await?;
        }
    }

    conversation.record_outbound().await?;

    Ok(redirect!(conversations::show, &company, &conversation))
}

pub(super) async fn approved_template(company_id: i64, id: i64, params: &[String]) -> laravel::Result<MessageTemplate> {
    let template = MessageTemplate::first_where(
        MessageTemplate::company_id.eq(company_id)
            & MessageTemplate::id.eq(id)
            & MessageTemplate::status.eq(TemplateStatus::Approved),
    )
    .await?;

    let Some(template) = template else {
        invalid!(message_template_id => "Only templates approved by Meta can be sent.");
    };
    if params.len() != template.variable_count() {
        invalid!(body_params => "Fill in every variable in the template.");
    }

    Ok(template)
}

/// Sends the template, or shows as a form error that the contact lacks a detail or the sending limit is used up.
pub(super) async fn send_template(
    contact: &Contact,
    template: &MessageTemplate,
    params: Vec<String>,
    user: &User,
) -> laravel::Result<()> {
    match inbox::send_template(contact, template, params, Some(user)).await {
        Ok(_) => Ok(()),
        Err(error) if error.is::<MissingDetail>() => invalid!(body_params => error.to_string()),
        Err(error) if error.is::<LimitReached>() => invalid!(message_template_id => error.to_string()),
        Err(error) => Err(error),
    }
}
