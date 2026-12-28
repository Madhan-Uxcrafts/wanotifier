use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::integrations;
use crate::models::{ApiKey, Company};

const MAX_KEYS: i64 = 20;

#[laravel::input]
#[validate(authenticated)]
pub struct ApiKeyForm {
    #[validate(required, max_length(100))]
    name: String,
}

/// Shows the key on the next page only. Afterwards nobody can read it again.
pub async fn store(company: Company, Valid(input): Valid<ApiKeyForm>) -> laravel::Result<Redirect> {
    if i64::try_from(company.api_keys().count().await?)? >= MAX_KEYS {
        invalid!(name => format!("A company can have at most {MAX_KEYS} keys. Revoke one you no longer use."));
    }

    let token = ApiKey::generate();
    create!(ApiKey {
        company: &company,
        name: input.name,
        token_hash: ApiKey::hash(&token),
        last_four: &token[token.len() - 4..],
    })
    .await?;

    inertia::flash("api_key", token)?;

    Ok(redirect!(integrations::index, &company))
}

pub async fn destroy(company: Company, api_key: ApiKey) -> laravel::Result<Redirect> {
    api_key.delete().await?;

    inertia::flash("success", "Key revoked. Requests with it are refused from now on.")?;

    Ok(redirect!(integrations::index, &company))
}
