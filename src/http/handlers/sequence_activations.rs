use laravel::inertia;
use laravel::prelude::*;

use crate::actions::sequences::{self, NotReady};
use crate::http::handlers::sequences::show;
use crate::models::{Company, Sequence};

pub async fn store(company: Company, sequence: Sequence) -> laravel::Result<Redirect> {
    match sequences::activate(&sequence).await {
        Ok(()) => inertia::flash("success", "Sequence switched on.")?,
        Err(error) if error.is::<NotReady>() => inertia::flash("error", error.to_string())?,
        Err(error) => return Err(error),
    }

    Ok(redirect!(show, &company, &sequence))
}

pub async fn destroy(company: Company, sequence: Sequence) -> laravel::Result<Redirect> {
    sequences::pause(&sequence).await?;

    inertia::flash(
        "success",
        "Sequence switched off. Everyone in it keeps their place until you switch it on again.",
    )?;

    Ok(redirect!(show, &company, &sequence))
}
