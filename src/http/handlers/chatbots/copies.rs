use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;

use crate::models::{Chatbot, Company, Flow};

/// Copies the draft to a new chatbot, which is off and unpublished.
pub async fn store(company: Company, chatbot: Chatbot) -> laravel::Result<Redirect> {
    let flow: Flow = (*chatbot.draft).clone();
    let name: String = chatbot.name.chars().take(93).collect();

    create!(Chatbot {
        company: &company,
        name: format!("{name} (copy)"),
        draft: flow,
    })
    .await?;
    inertia::flash("success", "Chatbot copied. The copy is off until you publish it.")?;

    Ok(redirect!(super::index, &company))
}
