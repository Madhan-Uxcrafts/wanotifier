use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::inbox;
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
            let template = MessageTemplate::find_or_fail(template_id).await?;
            if template.status != TemplateStatus::Approved {
                invalid!(message_template_id => "Only templates approved by Meta can be sent.");
            }
            if input.body_params.len() != template.variable_count() {
                invalid!(body_params => "Fill in every variable in the template.");
            }

            inbox::send_template(&contact, &template, input.body_params, &user).await?;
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
