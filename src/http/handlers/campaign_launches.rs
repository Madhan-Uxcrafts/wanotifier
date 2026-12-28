use laravel::auth::Authenticated;
use laravel::inertia;
use laravel::prelude::*;

use crate::actions::campaigns::{is_refusal, launch};
use crate::http::handlers::campaigns;
use crate::models::{Campaign, Company, User};

pub async fn store(company: Company, user: Authenticated<User>, campaign: Campaign) -> laravel::Result<Redirect> {
    match launch(&campaign, Some(&user)).await {
        Ok(queued) => inertia::flash("success", format!("Sending to {queued} contacts."))?,
        Err(error) if is_refusal(&error) => inertia::flash("error", error.to_string())?,
        Err(error) => return Err(error),
    }

    Ok(redirect!(campaigns::show, &company, &campaign))
}
