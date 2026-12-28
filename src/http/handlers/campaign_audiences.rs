use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::campaigns::Audience;
use crate::models::{Company, ContactList, SmartSegment, Tag};

#[laravel::input]
#[validate(authenticated)]
pub struct AudienceForm {
    #[serde(default)]
    #[validate(max_items(50))]
    contact_list_ids: Vec<i64>,
    #[serde(default)]
    #[validate(max_items(50))]
    smart_segment_ids: Vec<i64>,
    #[serde(default)]
    #[validate(max_items(50))]
    included_tag_ids: Vec<i64>,
    #[serde(default)]
    #[validate(max_items(50))]
    excluded_tag_ids: Vec<i64>,
}

/// Counts the contacts an unsaved broadcast would reach now.
pub async fn store(company: Company, Valid(input): Valid<AudienceForm>) -> laravel::Result<Json<Value>> {
    let segments = company
        .smart_segments()
        .filter(SmartSegment::id.is_in(&input.smart_segment_ids))
        .get()
        .await?;
    let audience = Audience {
        list_ids: ContactList::ids_in(company.id, &input.contact_list_ids).await?,
        segments,
        included_tag_ids: Tag::ids_in(company.id, &input.included_tag_ids).await?,
        excluded_tag_ids: Tag::ids_in(company.id, &input.excluded_tag_ids).await?,
    };
    let count = audience.contacts(company.id).count().await?;

    Ok(Json(json!({ "count": count })))
}
