use laravel::auth::Authenticated;
use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::conversation_replies::{approved_template, ensure_can_use, send_template};
use crate::http::handlers::conversations::{HIDDEN_CHAT, conversation_with, has_hidden_chat};
use crate::models::{Company, Contact, TemplateValues, User};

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
    if has_hidden_chat(&contact, &user).await? {
        invalid!(message_template_id => HIDDEN_CHAT);
    }

    let values = TemplateValues {
        header_media_id: input.header_media_id,
        body_params: input.body_params,
        button_params: input.button_params,
    };
    ensure_can_use(&user, company.id, values.header_media_id).await?;
    let template = approved_template(company.id, input.message_template_id, &values).await?;

    send_template(&contact, &template, values, &user).await?;

    conversation_with(&contact, &user).await?.record_reply(&user).await?;

    inertia::flash("success", format!("Template queued for {}.", contact.name))?;

    Ok(Redirect::back())
}
