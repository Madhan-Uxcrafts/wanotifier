use std::collections::BTreeMap;

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::validation::invalid;

use crate::models::{
    ButtonKind, Company, Contact, MediaFile, MediaKind, MessageTemplate, TemplateButton, TemplateCategory,
    TemplateStatus, TemplateValues, WhatsAppAccount,
};
use crate::services::whatsapp::{self, RemoteTemplate};

#[derive(Debug, Default)]
pub struct SyncSummary {
    pub created: usize,
    pub updated: usize,
    pub skipped: usize,
}

/// Brings templates made or approved in Meta's own tools into the app, matched by name.
pub async fn sync(company: &Company) -> laravel::Result<SyncSummary> {
    let mut by_name: BTreeMap<String, Vec<RemoteTemplate>> = BTreeMap::new();
    let account = WhatsAppAccount::of(company.id).await?;
    for template in whatsapp::list_templates(&account.business_account_id, &account.access_token).await? {
        by_name.entry(template.name.clone()).or_default().push(template);
    }

    let mut summary = SyncSummary::default();

    for (name, versions) in by_name {
        let local =
            MessageTemplate::first_where(MessageTemplate::company_id.eq(company.id) & MessageTemplate::name.eq(&name))
                .await?;

        // Template names are unique here but Meta allows one per language, so keep the language we already have.
        let Some(remote) = versions
            .iter()
            .find(|remote| local.as_ref().is_some_and(|local| local.language == remote.language))
            .or_else(|| versions.first())
        else {
            continue;
        };

        let Some(fields) = Fields::from_remote(remote) else {
            summary.skipped += 1;
            continue;
        };

        match local {
            Some(mut template) => {
                // Meta only gives a link to the sample that soon stops working, so keep the one we have...
                let header_media_id = template
                    .header_media_id
                    .filter(|_| fields.header_media_kind == template.header_media_kind);

                update!(template {
                    category: fields.category,
                    language: &remote.language,
                    header_text: fields.header_text,
                    header_media_kind: fields.header_media_kind,
                    header_media_id: header_media_id,
                    body: fields.body,
                    footer: fields.footer,
                    buttons: Json(fields.buttons),
                    status: fields.status,
                    meta_template_id: &remote.id,
                    rejection_reason: fields.rejection_reason,
                })
                .await?;

                summary.updated += 1;
            }
            None => {
                create!(MessageTemplate {
                    company: company,
                    name: &name,
                    category: fields.category,
                    language: &remote.language,
                    header_text: fields.header_text,
                    header_media_kind: fields.header_media_kind,
                    body: fields.body,
                    footer: fields.footer,
                    buttons: Json(fields.buttons),
                    status: fields.status,
                    meta_template_id: &remote.id,
                    rejection_reason: fields.rejection_reason,
                })
                .await?;

                summary.created += 1;
            }
        }
    }

    Ok(summary)
}

/// The IDs of the company's submitted templates that the WhatsApp Business account doesn't have, so it can't send them.
pub async fn missing_from(
    company: &Company,
    business_account_id: &str,
    access_token: &str,
) -> laravel::Result<Vec<i64>> {
    let submitted = company
        .message_templates()
        .filter(MessageTemplate::status.ne(TemplateStatus::Draft))
        .get()
        .await?;
    if submitted.is_empty() {
        return Ok(Vec::new());
    }

    let remote = whatsapp::list_templates(business_account_id, access_token).await?;

    Ok(submitted
        .iter()
        .filter(|template| {
            !remote
                .iter()
                .any(|remote| template.meta_template_id.as_ref() == Some(&remote.id))
        })
        .map(|template| template.id)
        .collect())
}

/// Checks what a message fills into a template, including that the header's file belongs to the template's company.
/// Fails with `InvalidInput`, whose errors are named after the fields of `TemplateValues`.
pub async fn check_values(template: &MessageTemplate, values: &TemplateValues) -> laravel::Result<()> {
    let mut errors = template.value_errors(values);

    if let Some(kind) = template.header_media_kind
        && !has_header_file(template, kind, values.header_media_id.or(template.header_media_id)).await?
    {
        errors.add(
            "header_media_id",
            format!("Choose a file for the header ({}).", kind.label().to_lowercase()),
        );
    }

    if errors.is_empty() { Ok(()) } else { Err(errors.into()) }
}

/// Checks that every `{detail}` in the values is one that some contact of the company may have.
pub async fn check_details(company_id: i64, values: &TemplateValues) -> laravel::Result<()> {
    for (field, texts) in [
        ("body_params", &values.body_params),
        ("button_params", &values.button_params),
    ] {
        for (index, text) in texts.iter().enumerate() {
            if let Some(detail) = Contact::unknown_detail(company_id, text).await? {
                invalid!(format!("{field}.{index}") => format!("None of your contacts has a detail called “{detail}”."));
            }
        }
    }

    Ok(())
}

/// Whether the body's variables are all that a message has to fill in, as the API and triggered messages can't give
/// a file or values for the buttons.
pub async fn needs_only_variables(template: &MessageTemplate) -> laravel::Result<bool> {
    let has_header = match template.header_media_kind {
        Some(kind) => has_header_file(template, kind, template.header_media_id).await?,
        None => true,
    };

    Ok(has_header && template.button_value_count() == 0)
}

async fn has_header_file(template: &MessageTemplate, kind: MediaKind, id: Option<i64>) -> laravel::Result<bool> {
    let Some(id) = id else {
        return Ok(false);
    };
    let file = MediaFile::first_where(MediaFile::company_id.eq(template.company_id) & MediaFile::id.eq(id)).await?;

    Ok(file.is_some_and(|file| file.kind == kind))
}

struct Fields {
    category: TemplateCategory,
    status: TemplateStatus,
    header_text: Option<String>,
    header_media_kind: Option<MediaKind>,
    body: String,
    footer: Option<String>,
    buttons: Vec<TemplateButton>,
    rejection_reason: Option<String>,
}

impl Fields {
    /// Returns `None` for templates this app can't send yet: header or named variables, and
    /// buttons for catalogs, forms or one-time passwords.
    fn from_remote(remote: &RemoteTemplate) -> Option<Fields> {
        let category = match remote.category.as_str() {
            "MARKETING" => TemplateCategory::Marketing,
            "UTILITY" => TemplateCategory::Utility,
            "AUTHENTICATION" => TemplateCategory::Authentication,
            _ => return None,
        };

        let (status, rejection_reason) = match remote.status.as_str() {
            "APPROVED" => (TemplateStatus::Approved, None),
            "PENDING" | "IN_APPEAL" => (TemplateStatus::Pending, None),
            "REJECTED" => (
                TemplateStatus::Rejected,
                remote.rejected_reason.clone().filter(|reason| reason != "NONE"),
            ),
            other => (
                TemplateStatus::Rejected,
                Some(format!("{} in Meta", other.to_lowercase())),
            ),
        };

        let mut fields = Fields {
            category,
            status,
            header_text: None,
            header_media_kind: None,
            body: String::new(),
            footer: None,
            buttons: Vec::new(),
            rejection_reason,
        };

        for component in &remote.components {
            match component.kind.as_str() {
                "HEADER" => match component.format.as_deref()? {
                    "TEXT" => fields.header_text = Some(component.text.clone().filter(|text| !text.contains("{{"))?),
                    "IMAGE" => fields.header_media_kind = Some(MediaKind::Image),
                    "VIDEO" => fields.header_media_kind = Some(MediaKind::Video),
                    "DOCUMENT" => fields.header_media_kind = Some(MediaKind::Document),
                    _ => return None,
                },
                "BODY" => fields.body = component.text.clone().unwrap_or_default(),
                "FOOTER" => fields.footer = component.text.clone(),
                "BUTTONS" => {
                    for button in &component.buttons {
                        let (kind, value) = match button.kind.as_str() {
                            "QUICK_REPLY" => (ButtonKind::QuickReply, None),
                            "URL" => (ButtonKind::Url, button.url.clone()),
                            "COPY_CODE" => (ButtonKind::CopyCode, button.example().map(str::to_owned)),
                            "PHONE_NUMBER" => (ButtonKind::PhoneNumber, button.phone_number.clone()),
                            _ => return None,
                        };

                        fields.buttons.push(TemplateButton {
                            kind,
                            text: if button.text.is_empty() {
                                "Copy code".to_owned()
                            } else {
                                button.text.clone()
                            },
                            example: button.example().filter(|_| kind == ButtonKind::Url).map(str::to_owned),
                            value,
                        });
                    }
                }
                _ => {}
            }
        }

        let has_named_variables = fields
            .body
            .split("{{")
            .skip(1)
            .any(|rest| !rest.starts_with(|character: char| character.is_ascii_digit()));

        (!fields.body.is_empty() && !has_named_variables).then_some(fields)
    }
}
