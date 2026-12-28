use laravel::http::UploadedFile;
use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::chatbots::transfer;
use crate::models::Company;

#[laravel::input]
#[validate(authenticated)]
pub struct ImportForm {
    #[validate(required)]
    file: UploadedFile,
}

pub async fn store(company: Company, Valid(input): Valid<ImportForm>) -> laravel::Result<Redirect> {
    let bytes = input.file.bytes().await?;
    if bytes.len() > transfer::MAX_BYTES {
        invalid!(file => "This file is too large for a chatbot.");
    }

    let imported = match transfer::import(&company, &bytes).await? {
        Ok(imported) => imported,
        Err(problem) => invalid!(file => problem),
    };
    if imported.missing.is_empty() {
        inertia::flash("success", "Chatbot imported. Check it, and then publish it.")?;
    } else {
        inertia::flash(
            "error",
            format!(
                "Chatbot imported, but this company doesn't have: {}. Choose something else in those steps.",
                imported.missing.join(", ")
            ),
        )?;
    }

    Ok(redirect!(super::edit, &company, &imported.chatbot))
}
