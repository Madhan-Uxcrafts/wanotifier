use laravel::db;
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::http::handlers::campaigns::{lock_unsent, show};
use crate::models::{Campaign, Company};

/// Keeps the broadcast, but nothing sends it until someone schedules or sends it again.
pub async fn destroy(company: Company, campaign: Campaign) -> laravel::Result<Redirect> {
    let cancelled = db::transaction(async |_| {
        let Some(mut campaign) = lock_unsent(&campaign).await? else {
            return Ok(false);
        };
        update!(campaign {
            scheduled_at: None::<Timestamp>,
            launch_error: None::<String>,
        })
        .await?;

        Ok(true)
    })
    .await?;

    if cancelled {
        inertia::flash(
            "success",
            "Schedule cancelled. The broadcast is saved, and won't be sent.",
        )?;
    } else {
        inertia::flash(
            "error",
            "It's too late to cancel. This broadcast has already been sent.",
        )?;
    }

    Ok(redirect!(show, &company, &campaign))
}
