use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::Company;

#[laravel::input(fills = Company)]
#[validate(authenticated)]
pub struct CompanySettings {
    #[validate(required, max_length(64))]
    timezone: String,
}

pub async fn edit(company: Company) -> Page {
    inertia::render("CompanySettings/Edit", props! { timezone => company.timezone })
}

pub async fn update(mut company: Company, Valid(input): Valid<CompanySettings>) -> laravel::Result<Redirect> {
    if laravel::now().in_tz(&input.timezone).is_err() {
        invalid!(timezone => "Choose a timezone from the list.");
    }

    update!(company { ..input }).await?;

    inertia::flash("success", "Settings saved.")?;

    Ok(redirect!(edit, &company))
}
