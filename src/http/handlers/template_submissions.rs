use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::actions::media::MediaError;
use crate::http::handlers::message_templates;
use crate::models::{Company, MediaFile, MessageTemplate, TemplateStatus, WhatsAppAccount};
use crate::services::whatsapp;

pub async fn store(company: Company, mut template: MessageTemplate) -> laravel::Result<Redirect> {
    if !message_templates::is_editable(&template) {
        inertia::flash("error", "This template has already been submitted.")?;

        return Ok(redirect!(message_templates::edit, &company, &template));
    }

    let submitted = match WhatsAppAccount::of(company.id).await {
        Ok(account) => submit(&account, &template).await,
        Err(error) => Err(error),
    };

    match submitted {
        Ok(meta_template_id) => {
            update!(template {
                status: TemplateStatus::Pending,
                meta_template_id: meta_template_id,
                rejection_reason: None::<String>,
            })
            .await?;

            inertia::flash("success", "Submitted to Meta. Approval usually takes a few minutes.")?;
        }
        Err(error) => inertia::flash("error", error.to_string())?,
    }

    Ok(redirect!(message_templates::edit, &company, &template))
}

async fn submit(account: &WhatsAppAccount, template: &MessageTemplate) -> laravel::Result<String> {
    let sample = match (template.header_media_kind, template.header_media_id) {
        (None, _) => None,
        (Some(_), None) => return Err(MediaError::Missing.into()),
        (Some(_), Some(id)) => {
            let file = MediaFile::find_or_fail(id).await?;
            Some(whatsapp::upload_sample(account, &file).await?)
        }
    };

    whatsapp::submit_template(account, template, sample.as_deref()).await
}
