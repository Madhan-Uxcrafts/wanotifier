use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::models::{Chatbot, Company};

pub async fn store(_company: Company, mut chatbot: Chatbot) -> laravel::Result<Redirect> {
    if chatbot.live_trigger.is_none() {
        inertia::flash("error", "Publish this chatbot before you switch it on.")?;
        return Ok(Redirect::back());
    }

    update!(chatbot { active: true }).await?;
    inertia::flash("success", format!("“{}” is on.", chatbot.name))?;

    Ok(Redirect::back())
}

/// People who are talking to the bot can finish. It only starts no new conversations.
pub async fn destroy(_company: Company, mut chatbot: Chatbot) -> laravel::Result<Redirect> {
    update!(chatbot { active: false }).await?;
    inertia::flash("success", format!("“{}” is off.", chatbot.name))?;

    Ok(Redirect::back())
}
