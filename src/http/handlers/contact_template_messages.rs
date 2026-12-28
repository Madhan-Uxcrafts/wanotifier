use laravel::auth::Authenticated;
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;

use crate::http::handlers::conversation_replies::{approved_template, send_template};
use crate::models::{Company, Contact, Conversation, TemplateValues, User};

#[laravel::input]
#[validate(authenticated)]
pub struct TemplateMessage {
    #[validate(required)]
    message_template_id: i64,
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
    contact: Contact,
    Valid(input): Valid<TemplateMessage>,
) -> laravel::Result<Redirect> {
    let values = TemplateValues {
        header_media_id: input.header_media_id,
        body_params: input.body_params,
        button_params: input.button_params,
    };
    let template = approved_template(company.id, input.message_template_id, &values).await?;

    send_template(&contact, &template, values, &user).await?;

    let mut conversation = Conversation::first_or_create(
        Conversation::contact_id.eq(contact.id),
        create!(Conversation {
            company: &company,
            last_message_at: laravel::now(),
            ..
        }),
    )
    .await?;
    conversation.record_outbound().await?;

    inertia::flash("success", format!("Template queued for {}.", contact.name))?;

    Ok(Redirect::back())
}
