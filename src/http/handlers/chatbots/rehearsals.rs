use laravel::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::exact;
use crate::actions::chatbots::rehearsal::{Move, Rehearsal, play};
use crate::models::{Chatbot, Company};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Turn {
    #[serde(default)]
    rehearsal: Rehearsal,
    action: Move,
}

/// Plays one turn of a test chat with the saved draft.
pub async fn store(_company: Company, chatbot: Chatbot, request: Request) -> laravel::Result<Json<Value>> {
    let turn: Turn = exact(&request)?;
    let (rehearsal, events) = Box::pin(play(&chatbot, turn.rehearsal, turn.action)).await?;

    Ok(Json(json!({ "rehearsal": rehearsal, "events": events })))
}
