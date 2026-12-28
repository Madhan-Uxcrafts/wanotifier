use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{Company, TAG_COLORS, Tag};

#[laravel::input(fills = Tag)]
#[validate(authenticated)]
pub struct NewTag {
    #[validate(required, max_length(50), unique(Tag::name, filter = Tag::company_id.eq(route::<Company>())))]
    name: String,
    #[validate(required, one_of(["slate", "red", "amber", "emerald", "sky", "indigo", "violet", "pink"]))]
    color: String,
}

#[laravel::input(fills = Tag)]
#[validate(authenticated)]
pub struct EditTag {
    #[validate(required, max_length(50), unique(Tag::name, ignore = route, filter = Tag::company_id.eq(route::<Company>())))]
    name: String,
    #[validate(required, one_of(["slate", "red", "amber", "emerald", "sky", "indigo", "violet", "pink"]))]
    color: String,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let tags = company
        .tags()
        .with_count(Tag::contacts)
        .order_by(Tag::name)
        .get()
        .await?;

    Ok(inertia::render("Tags/Index", props! { tags, colors => TAG_COLORS }))
}

pub async fn store(company: Company, Valid(input): Valid<NewTag>) -> laravel::Result<Redirect> {
    create!(Tag {
        company: &company,
        ..input
    })
    .await?;

    inertia::flash("success", "Tag created.")?;

    Ok(redirect!(index, &company))
}

pub async fn update(company: Company, mut tag: Tag, Valid(input): Valid<EditTag>) -> laravel::Result<Redirect> {
    update!(tag { ..input }).await?;

    inertia::flash("success", "Tag updated.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(company: Company, tag: Tag) -> laravel::Result<Redirect> {
    tag.delete().await?;

    inertia::flash("success", "Tag deleted. Its contacts were kept.")?;

    Ok(redirect!(index, &company))
}
