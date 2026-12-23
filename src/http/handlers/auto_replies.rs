use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{AutoReply, MatchType};

#[laravel::input(fills = AutoReply)]
#[validate(authenticated)]
pub struct AutoReplyForm {
    #[validate(required, max_length(100))]
    keyword: String,
    match_type: MatchType,
    #[validate(required, max_length(4096))]
    reply: String,
    #[serde(default)]
    active: bool,
}

pub async fn index() -> laravel::Result<Page> {
    let auto_replies = AutoReply::query().order_by(AutoReply::id).get().await?;

    Ok(inertia::render("AutoReplies/Index", props! { auto_replies }))
}

pub async fn create() -> Page {
    inertia::render("AutoReplies/Form", props! { auto_reply => None::<AutoReply> })
}

pub async fn store(Valid(input): Valid<AutoReplyForm>) -> laravel::Result<Redirect> {
    create!(AutoReply { ..input }).await?;

    inertia::flash("success", "Auto-reply saved.")?;

    Ok(redirect!(index))
}

pub async fn edit(auto_reply: AutoReply) -> Page {
    inertia::render("AutoReplies/Form", props! { auto_reply })
}

pub async fn update(mut auto_reply: AutoReply, Valid(input): Valid<AutoReplyForm>) -> laravel::Result<Redirect> {
    update!(auto_reply { ..input }).await?;

    inertia::flash("success", "Auto-reply updated.")?;

    Ok(redirect!(index))
}

pub async fn destroy(auto_reply: AutoReply) -> laravel::Result<Redirect> {
    auto_reply.delete().await?;

    inertia::flash("success", "Auto-reply deleted.")?;

    Ok(redirect!(index))
}
