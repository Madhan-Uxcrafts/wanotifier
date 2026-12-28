use laravel::inertia;
use laravel::prelude::*;

use crate::actions;
use crate::http::handlers::campaigns;
use crate::models::{Campaign, Company};

pub async fn store(company: Company, campaign: Campaign) -> laravel::Result<Redirect> {
    if campaign.is_launched() {
        inertia::flash("error", "This broadcast has already been sent.")?;

        return Ok(redirect!(campaigns::show, &company, &campaign));
    }

    let id = campaign.id;
    let queued = actions::campaigns::launch(campaign).await?;

    inertia::flash("success", format!("Sending to {queued} contacts."))?;

    Ok(redirect!(campaigns::show, &company, id))
}
