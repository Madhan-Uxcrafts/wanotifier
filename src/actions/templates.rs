use std::collections::BTreeMap;

use laravel::db::Json;
use laravel::model::{create, update};

use crate::models::{
    ButtonKind, Company, MessageTemplate, TemplateButton, TemplateCategory, TemplateStatus, WhatsAppAccount,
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
                update!(template {
                    category: fields.category,
                    language: &remote.language,
                    header_text: fields.header_text,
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

struct Fields {
    category: TemplateCategory,
    status: TemplateStatus,
    header_text: Option<String>,
    body: String,
    footer: Option<String>,
    buttons: Vec<TemplateButton>,
    rejection_reason: Option<String>,
}

impl Fields {
    /// Returns `None` for templates this app can't send yet: media headers, header variables, or buttons that need values.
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
            body: String::new(),
            footer: None,
            buttons: Vec::new(),
            rejection_reason,
        };

        for component in &remote.components {
            match component.kind.as_str() {
                "HEADER" => {
                    let text = component
                        .text
                        .clone()
                        .filter(|_| component.format.as_deref() == Some("TEXT"))?;
                    if text.contains("{{") {
                        return None;
                    }
                    fields.header_text = Some(text);
                }
                "BODY" => fields.body = component.text.clone().unwrap_or_default(),
                "FOOTER" => fields.footer = component.text.clone(),
                "BUTTONS" => {
                    for button in &component.buttons {
                        let (kind, value) = match button.kind.as_str() {
                            "QUICK_REPLY" => (ButtonKind::QuickReply, None),
                            "URL" if !button.url.as_deref().unwrap_or_default().contains("{{") => {
                                (ButtonKind::Url, button.url.clone())
                            }
                            "PHONE_NUMBER" => (ButtonKind::PhoneNumber, button.phone_number.clone()),
                            _ => return None,
                        };

                        fields.buttons.push(TemplateButton {
                            kind,
                            text: button.text.clone(),
                            value,
                        });
                    }
                }
                _ => {}
            }
        }

        (!fields.body.is_empty()).then_some(fields)
    }
}
