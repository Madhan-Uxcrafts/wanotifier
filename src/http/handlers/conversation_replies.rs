use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::inbox::MissingDetail;
use crate::actions::sending_limits::LimitReached;
use crate::actions::{chatbots, inbox, templates};
use crate::http::handlers::conversations;
use crate::models::{
    Company, Contact, Conversation, MessageContent, MessageTemplate, TemplateStatus, TemplateValues, User,
};

#[laravel::input]
#[validate(authenticated)]
pub struct Reply {
    /// Plain text, which is short for a text `content`.
    #[validate(max_length(4096))]
    body: Option<String>,
    content: Option<MessageContent>,
    #[validate(exists(MessageTemplate::id, filter = MessageTemplate::company_id.eq(route::<Company>())))]
    message_template_id: Option<i64>,
    #[serde(default)]
    #[validate(max_items(20), each(required, max_length(1024)))]
    body_params: Vec<String>,
    header_media_id: Option<i64>,
    #[serde(default)]
    #[validate(max_items(10), each(max_length(2000)))]
    button_params: Vec<String>,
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
            let values = TemplateValues {
                header_media_id: input.header_media_id,
                body_params: input.body_params,
                button_params: input.button_params,
            };
            let template = approved_template(contact.company_id, template_id, &values).await?;

            send_template(&contact, &template, values, &user).await?;
        }
        None => {
            let field = if input.content.is_some() { "content" } else { "body" };
            let content = input
                .content
                .unwrap_or_else(|| MessageContent::text(input.body.unwrap_or_default()))
                .normalized();
            if content == MessageContent::text("") {
                invalid!(body => "Write a message to send.");
            }
            if !conversation.can_send_text() {
                invalid!(body => "It's been more than 24 hours since this contact last wrote, so WhatsApp only allows a template now.");
            }

            content.validate(company.id, field).await?;

            inbox::send_content(&contact, content, Some(&*user)).await?;
        }
    }

    conversation.record_outbound().await?;
    chatbots::take_over(&conversation, None).await?;

    Ok(redirect!(conversations::show, &company, &conversation))
}

pub(super) async fn approved_template(
    company_id: i64,
    id: i64,
    values: &TemplateValues,
) -> laravel::Result<MessageTemplate> {
    let template = MessageTemplate::first_where(
        MessageTemplate::company_id.eq(company_id)
            & MessageTemplate::id.eq(id)
            & MessageTemplate::status.eq(TemplateStatus::Approved),
    )
    .await?;

    let Some(template) = template else {
        invalid!(message_template_id => "Only templates approved by Meta can be sent.");
    };
    templates::check_values(&template, values).await?;

    Ok(template)
}

/// Sends the template, or shows as a form error that the contact lacks a detail or the sending limit is used up.
pub(super) async fn send_template(
    contact: &Contact,
    template: &MessageTemplate,
    values: TemplateValues,
    user: &User,
) -> laravel::Result<()> {
    match Box::pin(inbox::send_template(contact, template, values, Some(user))).await {
        Ok(_) => Ok(()),
        Err(error) if error.is::<MissingDetail>() => invalid!(body_params => error.to_string()),
        Err(error) if error.is::<LimitReached>() => invalid!(message_template_id => error.to_string()),
        Err(error) => Err(error),
    }
}
