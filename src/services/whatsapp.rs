use hmac::{Hmac, KeyInit, Mac};
use laravel::http::client;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;

use crate::config::services::WhatsApp;
use crate::models::{ButtonKind, MessageTemplate, TemplateCategory};

#[derive(Debug, thiserror::Error)]
pub enum WhatsAppError {
    #[error("WhatsApp isn't configured yet: set {0} in the environment")]
    NotConfigured(&'static str),

    #[error("WhatsApp rejected the request: {0}")]
    Rejected(String),
}

/// Sends an approved template to one phone number and returns WhatsApp's message ID.
pub async fn send_template(to: &str, template: &MessageTemplate, params: &[String]) -> laravel::Result<String> {
    let config = config();
    let phone_number_id = required(&config.phone_number_id, "WHATSAPP_PHONE_NUMBER_ID")?;

    let mut components = Vec::new();
    if !params.is_empty() {
        let parameters: Vec<Value> = params
            .iter()
            .map(|text| json!({ "type": "text", "text": text }))
            .collect();

        components.push(json!({ "type": "body", "parameters": parameters }));
    }

    let response: SendResponse = post(
        &format!("{}/{phone_number_id}/messages", config.graph_url),
        json!({
            "messaging_product": "whatsapp",
            "to": to,
            "type": "template",
            "template": {
                "name": template.name,
                "language": { "code": template.language },
                "components": components,
            },
        }),
    )
    .await?;

    message_id(response)
}

/// Submits a template to Meta for review and returns Meta's template ID.
pub async fn submit_template(template: &MessageTemplate) -> laravel::Result<String> {
    let config = config();
    let account_id = required(&config.business_account_id, "WHATSAPP_BUSINESS_ACCOUNT_ID")?;

    let response: SubmitResponse = post(
        &format!("{}/{account_id}/message_templates", config.graph_url),
        json!({
            "name": template.name,
            "language": template.language,
            "category": category_name(template.category),
            "components": components(template),
        }),
    )
    .await?;

    Ok(response.id)
}

/// Sends a free-form text message, which WhatsApp only accepts within 24 hours of the contact's last message.
pub async fn send_text(to: &str, body: &str) -> laravel::Result<String> {
    let config = config();
    let phone_number_id = required(&config.phone_number_id, "WHATSAPP_PHONE_NUMBER_ID")?;

    let response: SendResponse = post(
        &format!("{}/{phone_number_id}/messages", config.graph_url),
        json!({
            "messaging_product": "whatsapp",
            "recipient_type": "individual",
            "to": to,
            "type": "text",
            "text": { "preview_url": false, "body": body },
        }),
    )
    .await?;

    message_id(response)
}

/// Fetches every template on the WhatsApp Business Account, following Meta's pagination.
pub async fn list_templates() -> laravel::Result<Vec<RemoteTemplate>> {
    let config = config();
    let account_id = required(&config.business_account_id, "WHATSAPP_BUSINESS_ACCOUNT_ID")?;
    let token = required(&config.access_token, "WHATSAPP_ACCESS_TOKEN")?.to_owned();

    let mut templates = Vec::new();
    let mut url = format!("{}/{account_id}/message_templates?limit=100", config.graph_url);

    // Meta caps a page at 100 templates; the guard stops a misbehaving cursor from looping forever.
    for _ in 0..50 {
        let response = client::get(&url).token(&token).await?;
        if response.failed() {
            return Err(rejection(&response.json().unwrap_or_default()).into());
        }

        let page: TemplatePage = response.json()?;
        templates.extend(page.data);

        match page.paging.and_then(|paging| paging.next) {
            Some(next) => url = next,
            None => break,
        }
    }

    Ok(templates)
}

#[derive(Debug, Deserialize)]
pub struct RemoteTemplate {
    pub id: String,
    pub name: String,
    pub language: String,
    pub status: String,
    pub category: String,
    #[serde(default)]
    pub components: Vec<RemoteComponent>,
    pub rejected_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RemoteComponent {
    #[serde(rename = "type")]
    pub kind: String,
    pub format: Option<String>,
    pub text: Option<String>,
    #[serde(default)]
    pub buttons: Vec<RemoteButton>,
}

#[derive(Debug, Deserialize)]
pub struct RemoteButton {
    #[serde(rename = "type")]
    pub kind: String,
    pub text: String,
    pub url: Option<String>,
    pub phone_number: Option<String>,
}

#[derive(Deserialize)]
struct TemplatePage {
    #[serde(default)]
    data: Vec<RemoteTemplate>,
    paging: Option<Paging>,
}

#[derive(Deserialize)]
struct Paging {
    next: Option<String>,
}

/// Checks Meta's `X-Hub-Signature-256` header against the raw webhook payload.
pub fn is_valid_signature(payload: &[u8], header: &str) -> bool {
    let config = config();
    let Some(secret) = config.app_secret.as_deref().filter(|secret| !secret.is_empty()) else {
        return false;
    };

    let Some(signature) = header.strip_prefix("sha256=").and_then(|hex| hex::decode(hex).ok()) else {
        return false;
    };

    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };

    mac.update(payload);
    mac.verify_slice(&signature).is_ok()
}

#[derive(Deserialize)]
struct SendResponse {
    #[serde(default)]
    messages: Vec<SentMessage>,
}

#[derive(Deserialize)]
struct SentMessage {
    id: String,
}

#[derive(Deserialize)]
struct SubmitResponse {
    id: String,
}

fn config() -> WhatsApp {
    laravel::config().section::<WhatsApp>().clone()
}

fn required<'a>(value: &'a Option<String>, name: &'static str) -> laravel::Result<&'a str> {
    match value.as_deref() {
        Some(value) if !value.is_empty() => Ok(value),
        _ => Err(WhatsAppError::NotConfigured(name).into()),
    }
}

async fn post<T: serde::de::DeserializeOwned>(url: &str, body: Value) -> laravel::Result<T> {
    let token = required(&config().access_token, "WHATSAPP_ACCESS_TOKEN")?.to_owned();
    let response = client::post(url).token(&token).json(body).await?;

    if response.failed() {
        return Err(rejection(&response.json().unwrap_or_default()).into());
    }

    Ok(response.json()?)
}

fn rejection(error: &Value) -> WhatsAppError {
    let message = error["error"]["error_user_msg"]
        .as_str()
        .or_else(|| error["error"]["message"].as_str())
        .unwrap_or("unknown error");

    WhatsAppError::Rejected(message.to_owned())
}

fn message_id(response: SendResponse) -> laravel::Result<String> {
    response
        .messages
        .into_iter()
        .next()
        .map(|message| message.id)
        .ok_or_else(|| WhatsAppError::Rejected("no message ID in the response".into()).into())
}

fn category_name(category: TemplateCategory) -> &'static str {
    match category {
        TemplateCategory::Marketing => "MARKETING",
        TemplateCategory::Utility => "UTILITY",
        TemplateCategory::Authentication => "AUTHENTICATION",
    }
}

fn components(template: &MessageTemplate) -> Vec<Value> {
    let mut components = Vec::new();

    if let Some(header) = &template.header_text {
        components.push(json!({ "type": "HEADER", "format": "TEXT", "text": header }));
    }

    let mut body = json!({ "type": "BODY", "text": template.body });
    let variables = template.variable_count();
    if variables > 0 {
        let samples: Vec<String> = (1..=variables).map(|index| format!("Sample {index}")).collect();
        body["example"] = json!({ "body_text": [samples] });
    }
    components.push(body);

    if let Some(footer) = &template.footer {
        components.push(json!({ "type": "FOOTER", "text": footer }));
    }

    if !template.buttons.is_empty() {
        let buttons: Vec<Value> = template
            .buttons
            .iter()
            .map(|button| match button.kind {
                ButtonKind::QuickReply => json!({ "type": "QUICK_REPLY", "text": button.text }),
                ButtonKind::Url => json!({ "type": "URL", "text": button.text, "url": button.value }),
                ButtonKind::PhoneNumber => {
                    json!({ "type": "PHONE_NUMBER", "text": button.text, "phone_number": button.value })
                }
            })
            .collect();

        components.push(json!({ "type": "BUTTONS", "buttons": buttons }));
    }

    components
}
