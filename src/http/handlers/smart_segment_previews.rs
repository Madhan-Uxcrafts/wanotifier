use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::smart_segments::contacts_matching;
use crate::models::{Company, SegmentGroup};

#[laravel::input]
#[validate(authenticated)]
pub struct SegmentPreview {
    #[validate(required, max_items(10))]
    filters: Vec<SegmentGroup>,
}

/// Counts the contacts an unsaved segment would hold.
pub async fn store(company: Company, Valid(input): Valid<SegmentPreview>) -> laravel::Result<Json<Value>> {
    let count = contacts_matching(company.id, &input.filters).await?;

    Ok(Json(json!({ "count": count })))
}
