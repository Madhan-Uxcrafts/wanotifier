use laravel::inertia::{self, Page, props};

use crate::models::{ApiKey, Company};

pub async fn index(company: Company) -> laravel::Result<Page> {
    let api_keys = company.api_keys().order_by(ApiKey::id.desc()).get().await?;

    Ok(inertia::render("Integrations/Index", props! { api_keys }))
}
