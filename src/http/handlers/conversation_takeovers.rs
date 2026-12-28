use laravel::auth::Authenticated;
use laravel::inertia;
use laravel::prelude::*;

use crate::actions::chatbots;
use crate::http::handlers::conversations;
use crate::models::{Company, Conversation, User};

pub async fn store(
    company: Company,
    user: Authenticated<User>,
    conversation: Conversation,
) -> laravel::Result<Redirect> {
    chatbots::take_over(&conversation, Some(&user)).await?;
    inertia::flash("success", "You're answering now. Bots stay out of this conversation.")?;

    Ok(redirect!(conversations::show, &company, &conversation))
}

pub async fn destroy(company: Company, conversation: Conversation) -> laravel::Result<Redirect> {
    chatbots::resume(&conversation).await?;
    inertia::flash("success", "Bots can answer in this conversation again.")?;

    Ok(redirect!(conversations::show, &company, &conversation))
}
