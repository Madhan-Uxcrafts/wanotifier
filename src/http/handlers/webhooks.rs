use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{Company, Webhook, WebhookDelivery, WebhookEvent};
use crate::services::webhooks::url_error;

const MAX_WEBHOOKS: i64 = 10;
const DELIVERIES_PER_PAGE: u64 = 20;

#[laravel::input]
#[validate(authenticated)]
pub struct WebhookForm {
    #[validate(required, max_length(2000))]
    url: String,
    #[validate(max_items(10))]
    events: Vec<WebhookEvent>,
    /// The page never receives the saved secret, so a blank field means "keep the current one".
    #[validate(min_length(16), max_length(255))]
    secret: Option<String>,
    #[serde(default)]
    remove_secret: bool,
    #[serde(default)]
    active: bool,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let webhooks = company.webhooks().order_by(Webhook::id).get().await?;

    Ok(inertia::render("Webhooks/Index", props! { webhooks }))
}

pub async fn store(company: Company, Valid(input): Valid<WebhookForm>) -> laravel::Result<Redirect> {
    check(&input)?;
    if i64::try_from(company.webhooks().count().await?)? >= MAX_WEBHOOKS {
        invalid!(url => format!("A company can have at most {MAX_WEBHOOKS} webhooks."));
    }

    let webhook = create!(Webhook {
        company: &company,
        url: input.url,
        events: input.events,
        secret: input.secret,
        active: input.active,
    })
    .await?;

    inertia::flash("success", "Webhook added.")?;

    Ok(redirect!(show, &company, &webhook))
}

pub async fn show(webhook: Webhook) -> laravel::Result<Page> {
    let deliveries = webhook
        .webhook_deliveries()
        .order_by(WebhookDelivery::id.desc())
        .paginate(DELIVERIES_PER_PAGE)
        .await?;
    let has_secret = webhook.secret.is_some();

    Ok(inertia::render(
        "Webhooks/Show",
        props! { webhook, has_secret, deliveries },
    ))
}

pub async fn update(
    company: Company,
    mut webhook: Webhook,
    Valid(input): Valid<WebhookForm>,
) -> laravel::Result<Redirect> {
    check(&input)?;

    if input.remove_secret || input.secret.is_some() {
        let secret = input.secret.filter(|_| !input.remove_secret);
        update!(webhook { secret }).await?;
    }
    update!(webhook {
        url: input.url,
        events: input.events,
        active: input.active,
    })
    .await?;

    inertia::flash("success", "Webhook saved.")?;

    Ok(redirect!(show, &company, &webhook))
}

pub async fn destroy(company: Company, webhook: Webhook) -> laravel::Result<Redirect> {
    webhook.delete().await?;

    inertia::flash("success", "Webhook deleted.")?;

    Ok(redirect!(index, &company))
}

fn check(input: &WebhookForm) -> laravel::Result<()> {
    if let Some(error) = url_error(&input.url) {
        invalid!(url => error);
    }
    if input.events.is_empty() {
        invalid!(events => "Choose at least one event.");
    }

    Ok(())
}
