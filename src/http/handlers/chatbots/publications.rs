use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::chatbots::publish;
use crate::models::{Chatbot, Company, User};

/// Makes the saved draft live, or answers with what's wrong with it.
pub async fn store(
    _company: Company,
    user: Authenticated<User>,
    chatbot: Chatbot,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let issues = publish(&chatbot, &user).await?;
    let status = if issues.is_empty() {
        StatusCode::CREATED
    } else {
        StatusCode::UNPROCESSABLE_ENTITY
    };

    Ok((status, Json(json!({ "issues": issues }))))
}
