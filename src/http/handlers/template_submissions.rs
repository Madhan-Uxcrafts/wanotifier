use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::http::handlers::message_templates;
use crate::models::{Company, MessageTemplate, TemplateStatus, WhatsAppAccount};
use crate::services::whatsapp;

pub async fn store(company: Company, mut template: MessageTemplate) -> laravel::Result<Redirect> {
    if !message_templates::is_editable(&template) {
        inertia::flash("error", "This template has already been submitted.")?;

        return Ok(redirect!(message_templates::edit, &company, &template));
    }

    let submitted = match WhatsAppAccount::of(company.id).await {
        Ok(account) => whatsapp::submit_template(&account, &template).await,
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
