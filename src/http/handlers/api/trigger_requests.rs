use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde_json::{Value, json};

use crate::actions::triggers::fire;
use crate::models::{Trigger, TriggerRequest};

/// Receives a call to a trigger's secret URL.
pub async fn store(Params(token): Params<String>, request: Request) -> laravel::Result<Response> {
    let trigger = Trigger::query()
        .with(Trigger::company)
        .filter(Trigger::token_hash.eq(Trigger::hash(&token)))
        .first()
        .await?
        .or_abort(404)?;
    laravel::abort_if(trigger.company.is_suspended(), 403)?;
    rate_limit::attempt(&format!("triggers:{}", trigger.id), Limit::per_minute(120)).await??;

    let payload = request
        .content()
        .and_then(|content| std::str::from_utf8(content).ok())
        // Postgres can't store this character in text...
        .filter(|payload| !payload.contains('\0'))
        .or_abort(400)?;
    let key = request
        .header("idempotency-key")
        .map(str::trim)
        .filter(|key| !key.is_empty());
    if key.is_some_and(|key| key.len() > 255) {
        laravel::abort!(400, "The Idempotency-Key header may have at most 255 characters.");
    }

    let fired = fire(&trigger, payload, key).await?;
    let response = Json(outcome(&fired.request)).with_status(fired.status);

    Ok(if fired.replayed {
        response.with_header("idempotent-replayed", "true")
    } else {
        response.into_response()
    })
}

fn outcome(request: &TriggerRequest) -> Value {
    match &request.error {
        Some(error) => json!({ "message": error, "request_id": request.id }),
        None => json!({
            "data": {
                "request_id": request.id,
                "status": request.status,
                "queued": request.queued,
                "skipped": request.skipped,
                "recipients": request.results,
            },
        }),
    }
}
