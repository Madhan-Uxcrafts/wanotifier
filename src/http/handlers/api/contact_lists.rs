use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{ApiKey, ContactList};

pub async fn index(key: Authenticated<ApiKey>) -> laravel::Result<Json<Value>> {
    let lists = ContactList::query()
        .filter(ContactList::company_id.eq(key.company_id))
        .with_count(ContactList::contacts)
        .order_by(ContactList::name)
        .get()
        .await?;
    let lists: Vec<Value> = lists
        .iter()
        .map(|list| json!({ "id": list.id, "name": list.name, "contacts": list.contacts.count() }))
        .collect();

    Ok(Json(json!({ "data": lists })))
}
