use laravel::inertia;
use laravel::prelude::*;

use crate::actions::campaigns::{CannotLaunch, launch};
use crate::actions::sending_limits::LimitReached;
use crate::http::handlers::campaigns;
use crate::models::{Campaign, Company};
use crate::services::whatsapp::WhatsAppError;

pub async fn store(company: Company, campaign: Campaign) -> laravel::Result<Redirect> {
    let id = campaign.id;
    let queued = match launch(campaign).await {
        Ok(queued) => queued,
        Err(error) if error.is::<CannotLaunch>() || error.is::<LimitReached>() || error.is::<WhatsAppError>() => {
            inertia::flash("error", error.to_string())?;

            return Ok(redirect!(campaigns::show, &company, id));
        }
        Err(error) => return Err(error),
    };

    inertia::flash("success", format!("Sending to {queued} contacts."))?;

    Ok(redirect!(campaigns::show, &company, id))
}
