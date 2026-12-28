use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::conversations::media_in;
use crate::models::{Company, MessageContent, QuickReply};

#[laravel::input]
#[validate(authenticated)]
pub struct QuickReplyForm {
    #[transform(lowercase)]
    #[validate(required, max_length(30), regex(r"\A[a-z0-9_-]+\z").message("Use only letters, numbers, dashes and underscores."))]
    shortcut: String,
    content: MessageContent,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let quick_replies = company.quick_replies().order_by(QuickReply::shortcut).get().await?;
    let media_ids = quick_replies.iter().filter_map(|reply| reply.content.media());
    let media = media_in(company.id, media_ids.map(|(id, _)| id).collect()).await?;

    Ok(inertia::render("QuickReplies/Index", props! { quick_replies, media }))
}

pub async fn store(company: Company, Valid(input): Valid<QuickReplyForm>) -> laravel::Result<Redirect> {
    ensure_unique_shortcut(&company, &input.shortcut, None).await?;
    let content = input.content.normalized();
    content.validate(company.id, "content").await?;

    create!(QuickReply {
        company: &company,
        shortcut: input.shortcut,
        content: content,
    })
    .await?;

    inertia::flash("success", "Quick reply saved.")?;

    Ok(redirect!(index, &company))
}

pub async fn update(
    company: Company,
    mut quick_reply: QuickReply,
    Valid(input): Valid<QuickReplyForm>,
) -> laravel::Result<Redirect> {
    ensure_unique_shortcut(&company, &input.shortcut, Some(quick_reply.id)).await?;
    let content = input.content.normalized();
    content.validate(company.id, "content").await?;

    update!(quick_reply {
        shortcut: input.shortcut,
        content: content,
    })
    .await?;

    inertia::flash("success", "Quick reply updated.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(company: Company, quick_reply: QuickReply) -> laravel::Result<Redirect> {
    quick_reply.delete().await?;

    inertia::flash("success", "Quick reply deleted.")?;

    Ok(redirect!(index, &company))
}

async fn ensure_unique_shortcut(company: &Company, shortcut: &str, ignore: Option<i64>) -> laravel::Result<()> {
    let mut existing = company.quick_replies().filter(QuickReply::shortcut.eq(shortcut));
    if let Some(id) = ignore {
        existing = existing.filter(QuickReply::id.ne(id));
    }

    if existing.exists().await? {
        invalid!(shortcut => "Another quick reply already uses this shortcut.");
    }

    Ok(())
}
