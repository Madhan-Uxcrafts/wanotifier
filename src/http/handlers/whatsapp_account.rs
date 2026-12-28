use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str;
use laravel::validation::invalid;

use crate::actions::templates;
use crate::http::handlers::whatsapp_webhooks;
use crate::models::{Company, MessageTemplate, TemplateStatus, WhatsAppAccount};
use crate::services::whatsapp;

#[laravel::input]
#[validate(authenticated)]
pub struct WhatsAppAccountForm {
    #[validate(
        required,
        max_length(50),
        regex(r"\A[0-9]+\z"),
        unique(WhatsAppAccount::phone_number_id, filter = WhatsAppAccount::company_id.ne(route::<Company>()))
    )]
    phone_number_id: String,
    #[validate(required, max_length(50), regex(r"\A[0-9]+\z"))]
    business_account_id: String,
    #[validate(max_length(50), regex(r"\A[0-9]+\z"))]
    app_id: Option<String>,
    #[validate(max_length(1024))]
    access_token: Option<String>,
    #[validate(max_length(255))]
    app_secret: Option<String>,
}

pub async fn edit(company: Company) -> laravel::Result<Page> {
    let account = company.whatsapp_account().first().await?;
    let webhook_url = route!(whatsapp_webhooks::show, &company)?;

    Ok(inertia::render("WhatsAppAccount/Edit", props! { account, webhook_url }))
}

pub async fn update(company: Company, Valid(input): Valid<WhatsAppAccountForm>) -> laravel::Result<Redirect> {
    let account = company.whatsapp_account().first().await?;

    // The page never receives the saved secrets, so a blank field means "keep the current one"...
    let access_token = filled(input.access_token).or_else(|| account.as_ref().map(|it| it.access_token.to_string()));
    let app_secret = filled(input.app_secret).or_else(|| account.as_ref().map(|it| it.app_secret.to_string()));
    let Some(access_token) = access_token else {
        invalid!(access_token => "Enter the access token from your Meta app.");
    };
    let Some(app_secret) = app_secret else {
        invalid!(app_secret => "Enter the app secret from your Meta app.");
    };

    match whatsapp::phone_number_ids(&input.business_account_id, &access_token).await {
        Ok(ids) if ids.contains(&input.phone_number_id) => {}
        Ok(_) => invalid!(phone_number_id => "This number isn't part of that WhatsApp Business account."),
        Err(error) => invalid!(access_token => error.to_string()),
    }

    // Meta keeps templates per business account. Disconnecting forgets which one they were approved on...
    let same_business = account
        .as_ref()
        .is_some_and(|account| account.business_account_id == input.business_account_id);
    let missing = if same_business {
        Vec::new()
    } else {
        match templates::missing_from(&company, &input.business_account_id, &access_token).await {
            Ok(missing) => missing,
            Err(error) => invalid!(access_token => error.to_string()),
        }
    };

    db::transaction(async |_| {
        match account {
            Some(mut account) => {
                update!(account {
                    phone_number_id: input.phone_number_id,
                    business_account_id: input.business_account_id,
                    app_id: input.app_id,
                    access_token: access_token,
                    app_secret: app_secret,
                })
                .await?;
            }
            None => {
                create!(WhatsAppAccount {
                    company: &company,
                    phone_number_id: input.phone_number_id,
                    business_account_id: input.business_account_id,
                    app_id: input.app_id,
                    access_token: access_token,
                    app_secret: app_secret,
                    verify_token: str::random(40),
                })
                .await?;
            }
        }

        for ids in missing.chunks(500) {
            update!(MessageTemplate::query().filter(MessageTemplate::id.is_in(ids)) {
                status: TemplateStatus::Draft,
                meta_template_id: None::<String>,
                rejection_reason: None::<String>,
            })
            .await?;
        }

        Ok(())
    })
    .await?;

    inertia::flash("success", "WhatsApp connected.")?;

    Ok(redirect!(edit, &company))
}

pub async fn destroy(company: Company) -> laravel::Result<Redirect> {
    if let Some(account) = company.whatsapp_account().first().await? {
        account.delete().await?;
    }

    inertia::flash("success", "WhatsApp disconnected.")?;

    Ok(redirect!(edit, &company))
}

fn filled(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}
