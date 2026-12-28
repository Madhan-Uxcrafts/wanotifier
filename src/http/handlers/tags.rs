use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::http::handlers::contacts::tags_in;
use crate::models::{Campaign, Company, SegmentField, Sequence, SmartSegment, TAG_COLORS, Tag};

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
    let tags = tags_in(company.id).await?;

    Ok(inertia::render("Tags/Index", props! { tags, colors => TAG_COLORS }))
}

pub async fn store(company: Company, Valid(input): Valid<NewTag>) -> laravel::Result<Redirect> {
    create!(Tag {
        company: &company,
        ..input
    })
    .await?;

    inertia::flash("success", "Tag created.")?;

    Ok(Redirect::back())
}

pub async fn update(company: Company, mut tag: Tag, Valid(input): Valid<EditTag>) -> laravel::Result<Redirect> {
    update!(tag { ..input }).await?;

    inertia::flash("success", "Tag updated.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(company: Company, tag: Tag) -> laravel::Result<Redirect> {
    if let Some(segment) = SmartSegment::using(company.id, SegmentField::Tag, tag.id).await? {
        inertia::flash(
            "error",
            format!("The smart segment “{}” uses this tag. Change it first.", segment.name),
        )?;
        return Ok(redirect!(index, &company));
    }

    // Without the tag, the broadcast would reach more people than it was meant for...
    if let Some(campaign) = Campaign::waiting_with_tag(&tag).await? {
        inertia::flash(
            "error",
            format!("The broadcast “{}” uses this tag. Change it first.", campaign.title),
        )?;
        return Ok(redirect!(index, &company));
    }

    if let Some(sequence) = Sequence::using(company.id, SegmentField::Tag, tag.id).await? {
        inertia::flash(
            "error",
            format!("The sequence “{}” uses this tag. Change it first.", sequence.name),
        )?;
        return Ok(redirect!(index, &company));
    }

    tag.delete().await?;

    inertia::flash("success", "Tag deleted. Its contacts were kept.")?;

    Ok(redirect!(index, &company))
}
