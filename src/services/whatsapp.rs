use hmac::{Hmac, KeyInit, Mac};
use laravel::http::client::{self, Attachment, Response, StreamedResponse};
use laravel::prelude::*;
use laravel::storage;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;

use crate::actions::media::MediaError;
use crate::config::services::WhatsApp;
use crate::models::{
    ButtonKind, Contact, MediaFile, MediaKind, MessageContent, MessageTemplate, TemplateButton, TemplateCategory,
    WhatsAppAccount,
};

#[derive(Debug, thiserror::Error)]
pub enum WhatsAppError {
    #[error("This company hasn't connected WhatsApp yet")]
    NotConnected,

    #[error("Meta needs your app's ID to check a template with a file. An owner can add it on the WhatsApp page.")]
    MissingAppId,

    #[error("WhatsApp rejected the request: {0}")]
    Rejected(String, Option<i64>),
}

/// A file that Meta already has, with the name that recipients see on documents.
#[derive(Debug, PartialEq)]
pub struct UploadedMedia {
    pub id: String,
    pub name: String,
}

/// Sends an approved template to one contact and returns WhatsApp's message ID.
pub async fn send_template(
    account: &WhatsAppAccount,
    contact: &Contact,
    template: &MessageTemplate,
    header: Option<&UploadedMedia>,
    params: &[String],
    button_params: &[String],
) -> laravel::Result<String> {
    send(
        account,
        contact,
        json!({
            "type": "template",
            "template": {
                "name": template.name,
                "language": { "code": template.language },
                "components": sent_components(template, header, params, button_params),
            },
        }),
    )
    .await
}

/// Sends free-form content, which WhatsApp only accepts within 24 hours of the contact's last message. `media` is the
/// uploaded copy of the content's file, if it has one.
pub async fn send_content(
    account: &WhatsAppAccount,
    contact: &Contact,
    content: &MessageContent,
    media: Option<&UploadedMedia>,
) -> laravel::Result<String> {
    send(account, contact, content_payload(content, media)).await
}

/// Tells the contact that their message, and every earlier one, was read. WhatsApp shows them blue ticks.
pub async fn mark_as_read(account: &WhatsAppAccount, wa_message_id: &str) -> laravel::Result<()> {
    let url = format!("{}/{}/messages", graph_url(), account.phone_number_id);
    let _: Value = post(
        account,
        &url,
        json!({ "messaging_product": "whatsapp", "status": "read", "message_id": wa_message_id }),
    )
    .await?;

    Ok(())
}

/// Uploads a stored file for sending and returns Meta's media ID.
pub async fn upload_media(account: &WhatsAppAccount, file: &MediaFile) -> laravel::Result<String> {
    let response = client::post(format!("{}/{}/media", graph_url(), account.phone_number_id))
        .token(&account.access_token)
        .timeout(2.minutes())
        .attach("file", attachment(file).await?)
        .form([("messaging_product", "whatsapp"), ("type", file.mime_type.as_str())])
        .await?;
    let response: IdResponse = decode(&response)?;

    Ok(response.id)
}

/// Opens the download of a file that a contact sent. Fails when Meta reports it to be larger than `limit` bytes.
pub async fn download_media(
    account: &WhatsAppAccount,
    media_id: &str,
    limit: u64,
) -> laravel::Result<StreamedResponse> {
    let url = format!("{}/{media_id}?phone_number_id={}", graph_url(), account.phone_number_id);
    let media: RemoteMedia = get(&url, &account.access_token).await?;
    if media.size() > limit {
        return Err(MediaError::TooLarge.into());
    }

    let response = client::get(&media.url)
        .token(&account.access_token)
        .timeout(1.minutes())
        .ensure_successful()
        .stream()
        .await?;

    Ok(response)
}

/// Uploads the sample of a template's header and returns the handle that `submit_template` needs.
pub async fn upload_sample(account: &WhatsAppAccount, file: &MediaFile) -> laravel::Result<String> {
    let app_id = account.app_id.as_deref().ok_or(WhatsAppError::MissingAppId)?;
    let session = client::post(format!("{}/{app_id}/uploads", graph_url()))
        .token(&account.access_token)
        .form([
            ("file_name", file.name.as_str()),
            ("file_length", &file.size.to_string()),
            ("file_type", &file.mime_type),
        ])
        .await?;
    let session: IdResponse = decode(&session)?;

    let upload = client::post(format!("{}/{}", graph_url(), session.id))
        .header("authorization", format!("OAuth {}", *account.access_token))
        .header("file_offset", "0")
        .timeout(2.minutes())
        .body(
            storage::get_with_limit(&file.path, file.kind.max_bytes()).await?,
            &file.mime_type,
        )
        .await?;
    let upload: UploadResponse = decode(&upload)?;

    Ok(upload.handle)
}

/// Submits a template to Meta for review and returns Meta's template ID. `sample` is the header file's upload handle.
pub async fn submit_template(
    account: &WhatsAppAccount,
    template: &MessageTemplate,
    sample: Option<&str>,
) -> laravel::Result<String> {
    let response: IdResponse = post(
        account,
        &format!("{}/{}/message_templates", graph_url(), account.business_account_id),
        json!({
            "name": template.name,
            "language": template.language,
            "category": category_name(template.category),
            "components": submitted_components(template, sample),
        }),
    )
    .await?;

    Ok(response.id)
}

/// Fetches every template on the WhatsApp Business Account, following Meta's pagination.
pub async fn list_templates(business_account_id: &str, access_token: &str) -> laravel::Result<Vec<RemoteTemplate>> {
    let mut templates = Vec::new();
    let mut url = format!("{}/{business_account_id}/message_templates?limit=100", graph_url());

    // Meta caps a page at 100 templates; the guard stops a misbehaving cursor from looping forever.
    for _ in 0..50 {
        let page: TemplatePage = get(&url, access_token).await?;
        templates.extend(page.data);

        match page.paging.and_then(|paging| paging.next) {
            Some(next) => url = next,
            None => break,
        }
    }

    Ok(templates)
}

/// Lists the phone numbers on a WhatsApp Business account, which only a token with access to it can do.
pub async fn phone_number_ids(business_account_id: &str, access_token: &str) -> laravel::Result<Vec<String>> {
    let url = format!(
        "{}/{business_account_id}/phone_numbers?fields=id&limit=100",
        graph_url()
    );
    let page: PhoneNumberPage = get(&url, access_token).await?;

    Ok(page.data.into_iter().map(|number| number.id).collect())
}

#[derive(Deserialize)]
struct PhoneNumberPage {
    #[serde(default)]
    data: Vec<PhoneNumber>,
}

#[derive(Deserialize)]
struct PhoneNumber {
    id: String,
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
    #[serde(default)]
    pub text: String,
    pub url: Option<String>,
    pub phone_number: Option<String>,
    example: Option<Value>,
}

impl RemoteButton {
    /// Meta gives a button's example as text or as a list with one text.
    pub fn example(&self) -> Option<&str> {
        let example = self.example.as_ref()?;

        example.as_str().or_else(|| example[0].as_str())
    }
}

#[derive(Deserialize)]
struct RemoteMedia {
    url: String,
    #[serde(default)]
    file_size: Value,
}

impl RemoteMedia {
    /// Meta gives the size as a number or as text.
    fn size(&self) -> u64 {
        self.file_size
            .as_u64()
            .or_else(|| self.file_size.as_str()?.parse().ok())
            .unwrap_or(0)
    }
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
pub fn is_valid_signature(account: &WhatsAppAccount, payload: &[u8], header: &str) -> bool {
    let Some(signature) = header.strip_prefix("sha256=").and_then(|hex| hex::decode(hex).ok()) else {
        return false;
    };

    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(account.app_secret.as_bytes()) else {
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
struct IdResponse {
    id: String,
}

#[derive(Deserialize)]
struct UploadResponse {
    #[serde(rename = "h")]
    handle: String,
}

fn graph_url() -> String {
    laravel::config().section::<WhatsApp>().graph_url.clone()
}

async fn get<T: serde::de::DeserializeOwned>(url: &str, access_token: &str) -> laravel::Result<T> {
    decode(&client::get(url).token(access_token).await?)
}

async fn post<T: serde::de::DeserializeOwned>(account: &WhatsAppAccount, url: &str, body: Value) -> laravel::Result<T> {
    decode(&client::post(url).token(&account.access_token).json(body).await?)
}

async fn send(account: &WhatsAppAccount, contact: &Contact, mut message: Value) -> laravel::Result<String> {
    message["messaging_product"] = json!("whatsapp");
    message["recipient_type"] = json!("individual");
    match &contact.phone {
        Some(phone) => message["to"] = json!(phone),
        None => message["recipient"] = json!(contact.wa_user_id),
    }
    let url = format!("{}/{}/messages", graph_url(), account.phone_number_id);

    message_id(post(account, &url, message).await?)
}

/// Streams the file from disk when it can, so that a large document isn't held in memory.
async fn attachment(file: &MediaFile) -> laravel::Result<Attachment> {
    let attachment = match storage::path(&file.path)? {
        Some(path) => Attachment::from_path(path).named(&file.name),
        None => {
            let contents = storage::get_with_limit(&file.path, file.kind.max_bytes()).await?;
            Attachment::from_data(contents, &file.name)
        }
    };

    Ok(attachment.mime(&file.mime_type))
}

fn decode<T: serde::de::DeserializeOwned>(response: &Response) -> laravel::Result<T> {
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

    WhatsAppError::Rejected(message.to_owned(), error["error"]["code"].as_i64())
}

fn message_id(response: SendResponse) -> laravel::Result<String> {
    response
        .messages
        .into_iter()
        .next()
        .map(|message| message.id)
        .ok_or_else(|| WhatsAppError::Rejected("no message ID in the response".into(), None).into())
}

fn category_name(category: TemplateCategory) -> &'static str {
    match category {
        TemplateCategory::Marketing => "MARKETING",
        TemplateCategory::Utility => "UTILITY",
        TemplateCategory::Authentication => "AUTHENTICATION",
    }
}

/// Meta's format of any content the app sends.
fn content_payload(content: &MessageContent, media: Option<&UploadedMedia>) -> Value {
    let interactive = match content {
        MessageContent::Text { body } => {
            return json!({ "type": "text", "text": { "preview_url": false, "body": body } });
        }
        MessageContent::Image { caption, .. } => return media_payload("image", media, caption.as_deref()),
        MessageContent::Video { caption, .. } => return media_payload("video", media, caption.as_deref()),
        MessageContent::Audio { .. } => return media_payload("audio", media, None),
        MessageContent::Document { caption, .. } => {
            let mut payload = media_payload("document", media, caption.as_deref());
            payload["document"]["filename"] = json!(media.map(|media| &media.name));
            return payload;
        }
        MessageContent::Buttons {
            header,
            body,
            footer,
            buttons,
        } => {
            let buttons: Vec<Value> = buttons
                .iter()
                .map(|button| json!({ "type": "reply", "reply": { "id": button.id, "title": button.title } }))
                .collect();

            framed(
                "button",
                header.as_deref(),
                body,
                footer.as_deref(),
                json!({ "buttons": buttons }),
            )
        }
        MessageContent::List {
            header,
            body,
            footer,
            button,
            sections,
        } => {
            let sections: Vec<Value> = sections
                .iter()
                .map(|section| {
                    let rows: Vec<Value> = section
                        .rows
                        .iter()
                        .map(|row| {
                            let mut payload = json!({ "id": row.id, "title": row.title });
                            if let Some(description) = &row.description {
                                payload["description"] = json!(description);
                            }
                            payload
                        })
                        .collect();

                    let mut payload = json!({ "rows": rows });
                    if !section.title.is_empty() {
                        payload["title"] = json!(section.title);
                    }
                    payload
                })
                .collect();

            framed(
                "list",
                header.as_deref(),
                body,
                footer.as_deref(),
                json!({ "button": button, "sections": sections }),
            )
        }
        MessageContent::UrlButton {
            header,
            body,
            footer,
            button,
            url,
        } => framed(
            "cta_url",
            header.as_deref(),
            body,
            footer.as_deref(),
            json!({ "name": "cta_url", "parameters": { "display_text": button, "url": url } }),
        ),
        MessageContent::LocationRequest { body } => framed(
            "location_request_message",
            None,
            body,
            None,
            json!({ "name": "send_location" }),
        ),
    };

    json!({ "type": "interactive", "interactive": interactive })
}

fn media_payload(kind: &str, media: Option<&UploadedMedia>, caption: Option<&str>) -> Value {
    let mut file = json!({ "id": media.map(|media| &media.id) });
    if let Some(caption) = caption {
        file["caption"] = json!(caption);
    }

    json!({ "type": kind, kind: file })
}

fn framed(kind: &str, header: Option<&str>, body: &str, footer: Option<&str>, action: Value) -> Value {
    let mut interactive = json!({ "type": kind, "body": { "text": body }, "action": action });
    if let Some(header) = header {
        interactive["header"] = json!({ "type": "text", "text": header });
    }
    if let Some(footer) = footer {
        interactive["footer"] = json!({ "text": footer });
    }

    interactive
}

/// The parts of a template that differ between messages.
fn sent_components(
    template: &MessageTemplate,
    header: Option<&UploadedMedia>,
    params: &[String],
    button_params: &[String],
) -> Vec<Value> {
    let mut components = Vec::new();

    if let (Some(kind), Some(media)) = (template.header_media_kind, header) {
        let mut parameter = media_payload(kind.as_str(), Some(media), None);
        if kind == MediaKind::Document {
            parameter["document"]["filename"] = json!(media.name);
        }
        components.push(json!({ "type": "header", "parameters": [parameter] }));
    }

    if !params.is_empty() {
        let parameters: Vec<Value> = params
            .iter()
            .map(|text| json!({ "type": "text", "text": text }))
            .collect();

        components.push(json!({ "type": "body", "parameters": parameters }));
    }

    let buttons = template
        .buttons
        .iter()
        .enumerate()
        .filter(|(_, button)| button.needs_value());
    for ((index, button), value) in buttons.zip(button_params) {
        let (sub_type, parameter) = match button.kind {
            ButtonKind::CopyCode => ("copy_code", json!({ "type": "coupon_code", "coupon_code": value })),
            _ => ("url", json!({ "type": "text", "text": encode_for_url(value) })),
        };

        components.push(json!({
            "type": "button",
            "sub_type": sub_type,
            "index": index.to_string(),
            "parameters": [parameter],
        }));
    }

    components
}

/// Encodes spaces and other characters that can't stand in a web address, leaving the rest as the member typed it.
fn encode_for_url(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_graphic() && !b"\"<>\\^`{|}".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn submitted_components(template: &MessageTemplate, sample: Option<&str>) -> Vec<Value> {
    let mut components = Vec::new();

    if let Some(header) = &template.header_text {
        components.push(json!({ "type": "HEADER", "format": "TEXT", "text": header }));
    }

    if let Some(kind) = template.header_media_kind {
        components.push(json!({
            "type": "HEADER",
            "format": kind.as_str().to_uppercase(),
            "example": { "header_handle": [sample] },
        }));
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
        let buttons: Vec<Value> = template.buttons.iter().map(submitted_button).collect();

        components.push(json!({ "type": "BUTTONS", "buttons": buttons }));
    }

    components
}

fn submitted_button(button: &TemplateButton) -> Value {
    match button.kind {
        ButtonKind::QuickReply => json!({ "type": "QUICK_REPLY", "text": button.text }),
        ButtonKind::Url if button.needs_value() => {
            json!({ "type": "URL", "text": button.text, "url": button.value, "example": [button.example] })
        }
        ButtonKind::Url => json!({ "type": "URL", "text": button.text, "url": button.value }),
        ButtonKind::PhoneNumber => {
            json!({ "type": "PHONE_NUMBER", "text": button.text, "phone_number": button.value })
        }
        ButtonKind::CopyCode => json!({ "type": "COPY_CODE", "example": button.value }),
    }
}
