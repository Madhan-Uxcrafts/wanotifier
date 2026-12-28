use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::http::handlers::triggers;
use crate::models::{Company, Trigger};

/// Gives the trigger a new secret URL, for when the old one got into the wrong hands.
pub async fn store(company: Company, mut trigger: Trigger) -> laravel::Result<Redirect> {
    let token = Trigger::new_token();
    update!(trigger {
        token_hash: Trigger::hash(&token),
        token,
    })
    .await?;

    inertia::flash("success", "The URL was replaced. The old one no longer works.")?;

    Ok(redirect!(triggers::show, &company, &trigger))
}
