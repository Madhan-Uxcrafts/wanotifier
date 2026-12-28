use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{ApiKey, Tag};

pub async fn index(key: Authenticated<ApiKey>) -> laravel::Result<Json<Value>> {
    let tags = Tag::query()
        .filter(Tag::company_id.eq(key.company_id))
        .with_count(Tag::contacts)
        .order_by(Tag::name)
        .get()
        .await?;
    let tags: Vec<Value> = tags
        .iter()
        .map(|tag| json!({ "id": tag.id, "name": tag.name, "color": tag.color, "contacts": tag.contacts.count() }))
        .collect();

    Ok(Json(json!({ "data": tags })))
}
