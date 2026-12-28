use laravel::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::exact;
use crate::actions::chatbots::{Saved, checks, save_draft};
use crate::models::{Chatbot, Company, Flow};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    revision: i64,
    flow: Value,
}

/// Saves the editor's work and answers with what still has to be done before it can be published.
pub async fn update(
    _company: Company,
    chatbot: Chatbot,
    request: Request,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let draft: Draft = exact(&request)?;
    let flow = match Flow::read(draft.flow) {
        Ok(flow) => flow,
        Err(message) => return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "message": message })))),
    };

    let revision = match save_draft(&chatbot, draft.revision, &flow).await? {
        Saved::Yes(revision) => revision,
        Saved::Outdated => {
            let message = "Someone else changed this chatbot in the meantime. Reload the page to go on from there.";

            return Ok((StatusCode::CONFLICT, Json(json!({ "message": message }))));
        }
    };
    let issues = Box::pin(checks::issues(&chatbot, &flow)).await?;

    Ok((StatusCode::OK, Json(json!({ "revision": revision, "issues": issues }))))
}
