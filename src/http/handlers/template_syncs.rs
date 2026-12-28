use laravel::inertia;
use laravel::prelude::*;

use crate::actions::templates;
use crate::http::handlers::message_templates;
use crate::models::Company;

pub async fn store(company: Company) -> laravel::Result<Redirect> {
    match templates::sync(&company).await {
        Ok(summary) => {
            let mut message = format!(
                "Synced from Meta: {} new, {} updated.",
                summary.created, summary.updated
            );
            if summary.skipped > 0 {
                message.push_str(&format!(
                    " {} skipped because they use a header variable, named variables, or buttons this app can't fill in yet.",
                    summary.skipped
                ));
            }

            inertia::flash("success", message)?;
        }
        Err(error) => inertia::flash("error", error.to_string())?,
    }

    Ok(redirect!(message_templates::index, &company))
}
