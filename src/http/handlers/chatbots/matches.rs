use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::chatbots::winner;
use crate::models::Company;

#[laravel::input]
#[validate(authenticated)]
pub struct Example {
    #[validate(required, max_length(4096))]
    text: String,
    #[serde(default)]
    is_new_contact: bool,
}

/// Which chatbot would answer a message.
pub async fn store(company: Company, Valid(input): Valid<Example>) -> laravel::Result<Json<Value>> {
    let chatbot = winner(company.id, Some(&input.text), input.is_new_contact).await?;

    Ok(Json(json!({ "chatbot_id": chatbot.map(|chatbot| chatbot.id) })))
}
