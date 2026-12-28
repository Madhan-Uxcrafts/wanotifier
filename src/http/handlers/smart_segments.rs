use laravel::db::Json;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::contacts::{lists_in, tags_in};
use crate::models::{Company, Contact, ContactAttribute, SegmentGroup, SmartSegment};

#[laravel::input]
#[validate(authenticated)]
pub struct SegmentForm {
    #[validate(required, max_length(25))]
    name: String,
    #[validate(required, max_items(10))]
    filters: Vec<SegmentGroup>,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let segments = company
        .smart_segments()
        .order_by(SmartSegment::updated_at.desc())
        .get()
        .await?;

    let mut counts = Vec::with_capacity(segments.len());
    for segment in &segments {
        counts.push(contacts_matching(company.id, &segment.filters).await?);
    }

    Ok(inertia::render(
        "SmartSegments/Index",
        props! {
            segments,
            counts,
            lists => lists_in(company.id).await?,
            tags => tags_in(company.id).await?,
            attribute_names => ContactAttribute::names_for(company.id).await?,
        },
    ))
}

pub async fn store(company: Company, Valid(input): Valid<SegmentForm>) -> laravel::Result<Redirect> {
    ensure_unique_name(company.id, &input.name, None).await?;

    create!(SmartSegment {
        company: &company,
        name: input.name,
        filters: Json(input.filters),
    })
    .await?;

    inertia::flash("success", "Smart segment saved.")?;

    Ok(redirect!(index, &company))
}

pub async fn update(
    company: Company,
    mut smart_segment: SmartSegment,
    Valid(input): Valid<SegmentForm>,
) -> laravel::Result<Redirect> {
    ensure_unique_name(company.id, &input.name, Some(smart_segment.id)).await?;

    update!(smart_segment {
        name: input.name,
        filters: Json(input.filters)
    })
    .await?;

    inertia::flash("success", "Smart segment saved.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(company: Company, smart_segment: SmartSegment) -> laravel::Result<Redirect> {
    smart_segment.delete().await?;

    inertia::flash("success", "Smart segment deleted. Its contacts were kept.")?;

    Ok(redirect!(index, &company))
}

pub(super) async fn contacts_matching(company_id: i64, filters: &[SegmentGroup]) -> laravel::Result<u64> {
    Contact::query()
        .filter(Contact::company_id.eq(company_id))
        .filter(SmartSegment::matches(filters))
        .count()
        .await
}

async fn ensure_unique_name(company_id: i64, name: &str, ignore: Option<i64>) -> laravel::Result<()> {
    let taken = SmartSegment::query()
        .filter(SmartSegment::company_id.eq(company_id) & SmartSegment::name.eq(name))
        .filter(SmartSegment::id.ne(ignore.unwrap_or_default()))
        .exists()
        .await?;

    if taken {
        invalid!(name => "Another segment already has this name.");
    }

    Ok(())
}
