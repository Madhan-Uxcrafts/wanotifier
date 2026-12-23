use laravel::config::Section;
use laravel::prelude::*;
use serde::Deserialize;

use crate::actions;
use crate::config::services::WhatsApp;
use crate::services::whatsapp;

#[derive(Deserialize)]
struct Verification {
    #[serde(rename = "hub.mode")]
    mode: String,
    #[serde(rename = "hub.verify_token")]
    verify_token: String,
    #[serde(rename = "hub.challenge")]
    challenge: String,
}

/// Answers Meta's one-time check when the webhook URL is saved in the app dashboard.
pub async fn show(config: Section<WhatsApp>, request: Request) -> laravel::Result<String> {
    // Meta's parameter names contain dots, which typed query structs treat as nesting...
    let verification: Option<Verification> = serde_urlencoded::from_str(request.uri().query().unwrap_or_default()).ok();

    let expected = config.verify_token.as_deref().filter(|token| !token.is_empty());
    let challenge = verification
        .filter(|verification| verification.mode == "subscribe" && expected == Some(verification.verify_token.as_str()))
        .map(|verification| verification.challenge);

    challenge.or_abort(403)
}

pub async fn store(request: Request) -> laravel::Result<&'static str> {
    let payload = request.content().or_abort(400)?;
    let signature = request.header("x-hub-signature-256").unwrap_or_default();

    laravel::abort_if(!whatsapp::is_valid_signature(payload, signature), 401)?;

    let notification = serde_json::from_slice(payload).ok().or_abort(400)?;

    actions::webhooks::record(notification).await?;

    Ok("OK")
}
