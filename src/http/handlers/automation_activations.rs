use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::http::handlers::automations::edit;
use crate::models::{Automation, Company};

pub async fn store(company: Company, mut automation: Automation) -> laravel::Result<Redirect> {
    if automation.content.is_none() {
        inertia::flash("error", "Write the message first, then switch it on.")?;

        return Ok(redirect!(edit, &company, &automation));
    }

    if automation.active_since.is_none() {
        update!(automation {
            active_since: laravel::now()
        })
        .await?;
    }

    Ok(Redirect::back())
}

pub async fn destroy(_company: Company, mut automation: Automation) -> laravel::Result<Redirect> {
    update!(automation {
        active_since: None::<Timestamp>
    })
    .await?;

    Ok(Redirect::back())
}
