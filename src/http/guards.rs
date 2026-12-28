use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::model::update;
use laravel::prelude::*;

use crate::models::ApiKey;

/// Finds the API key in the `Authorization: Bearer` header. Keys in the URL are never read, since URLs end up in logs.
#[singleton]
pub struct ApiKeys;

impl RequestGuard for ApiKeys {
    type User = ApiKey;

    async fn user(&self, request: &mut Request) -> laravel::Result<Option<ApiKey>> {
        let Some(mut key) = find(request.bearer_token()).await? else {
            let error = laravel::abort_with(401, "Send a valid API key in the Authorization: Bearer header.");

            return Err(error.with_header("www-authenticate", "Bearer"));
        };

        laravel::abort_if(key.company.is_suspended(), 403)?;

        // Once a minute is precise enough, and saves a write on most requests...
        let now = laravel::now();
        if key
            .last_used_at
            .is_none_or(|used| used < now.minus(1.minutes()).timestamp())
        {
            update!(key { last_used_at: now }).await?;
        }

        Ok(Some(key))
    }
}

async fn find(token: Option<&str>) -> laravel::Result<Option<ApiKey>> {
    let Some(token) = token else {
        return Ok(None);
    };

    ApiKey::query()
        .with(ApiKey::company)
        .filter(ApiKey::token_hash.eq(ApiKey::hash(token)))
        .first()
        .await
}
