use std::collections::BTreeMap;

use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::contacts::{ContactDetails, save};
use crate::http::handlers::contacts::ContactFilters;
use crate::http::resources::ContactResource;
use crate::models::{ApiKey, Contact, ContactAttribute, ContactList, Tag};

/// `list` and `tag` are text here, so that a wrong ID is an error instead of a filter that silently does nothing.
#[laravel::query]
pub struct ContactQuery {
    search: Option<String>,
    list: Option<String>,
    tag: Option<String>,
    status: Option<String>,
    per_page: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionStatus {
    Subscribed,
    Unsubscribed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SaveMode {
    #[default]
    Merge,
    Replace,
}

#[laravel::input]
#[validate(anyone)]
pub struct ContactInput {
    #[validate(required, regex(r"\A\+?[0-9][0-9 ()-]{6,24}\z"))]
    phone: String,
    #[validate(max_length(255))]
    name: Option<String>,
    #[validate(max_length(120))]
    first_name: Option<String>,
    #[validate(max_length(120))]
    last_name: Option<String>,
    #[transform(lowercase)]
    #[validate(email, max_length(255))]
    email: Option<String>,
    status: Option<SubscriptionStatus>,
    #[validate(max_items(50), each(required, max_length(255)))]
    lists: Option<Vec<String>>,
    #[validate(max_items(50), each(required, max_length(50)))]
    tags: Option<Vec<String>>,
    attributes: Option<BTreeMap<String, Value>>,
    #[serde(default)]
    mode: SaveMode,
}

pub async fn index(
    key: Authenticated<ApiKey>,
    Query(query): Query<ContactQuery>,
) -> laravel::Result<Json<Paginator<ContactResource>>> {
    if query.search.as_ref().is_some_and(|search| search.chars().count() > 100) {
        invalid!(search => "Search for at most 100 characters.");
    }
    let per_page = match query.per_page.as_deref().map(str::parse::<u64>) {
        None => 25,
        Some(Ok(per_page @ 1..=100)) => per_page,
        Some(_) => invalid!(per_page => "Choose from 1 to 100 contacts per page."),
    };
    let subscribed = match query.status.as_deref() {
        None => None,
        Some("subscribed") => Some(true),
        Some("unsubscribed") => Some(false),
        Some(_) => invalid!(status => "The status is subscribed or unsubscribed."),
    };

    let filters = ContactFilters {
        search: query.search,
        list: match query.list {
            None => None,
            Some(id) => match ContactList::ids_in(key.company_id, &[id.parse().unwrap_or_default()]).await?[..] {
                [id] => Some(id),
                _ => invalid!(list => "There is no list with this ID."),
            },
        },
        tags: match query.tag {
            None => Vec::new(),
            Some(id) => match Tag::ids_in(key.company_id, &[id.parse().unwrap_or_default()]).await?[..] {
                [id] => vec![id],
                _ => invalid!(tag => "There is no tag with this ID."),
            },
        },
        subscribed,
        saved: None,
    };

    let contacts = filters
        .apply(key.company_id)
        .with((Contact::contact_lists, Contact::tags, Contact::custom_attributes))
        .order_by(Contact::id)
        .paginate(per_page)
        .await?
        .with_query_string()
        .map(ContactResource::from);

    Ok(Json(contacts))
}

pub async fn show(key: Authenticated<ApiKey>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    let contact = Contact::first_where(Contact::company_id.eq(key.company_id) & Contact::id.eq(id))
        .await?
        .or_abort(404)?;

    Ok(Json(json!({ "data": ContactResource::find(contact.id).await? })))
}

pub async fn store(key: Authenticated<ApiKey>, Valid(input): Valid<ContactInput>) -> laravel::Result<Response> {
    let phone = valid_phone("phone", &input.phone)?;
    let attributes = input.attributes.map(attribute_values).transpose()?;

    let (contact, created) = save(
        key.company_id,
        &ContactDetails {
            phone,
            name: input.name,
            first_name: input.first_name,
            last_name: input.last_name,
            email: input.email,
            subscribed: input.status.map(|status| status == SubscriptionStatus::Subscribed),
            lists: input.lists,
            tags: input.tags,
            attributes,
            replace: input.mode == SaveMode::Replace,
        },
    )
    .await?;

    let status = if created { StatusCode::CREATED } else { StatusCode::OK };

    Ok(Json(json!({ "data": ContactResource::find(contact.id).await? }))
        .with_status(status)
        .into_response())
}

pub(super) fn valid_phone(field: &'static str, phone: &str) -> laravel::Result<String> {
    let phone = Contact::normalize_phone(phone);
    if !Contact::PHONE_DIGITS.contains(&phone.len()) {
        invalid!(field.to_owned() => "Send the full number with its country code, which has 7 to 20 digits.");
    }

    Ok(phone)
}

/// Attributes are stored as text, but systems also send numbers, and `null` to remove one.
fn attribute_values(attributes: BTreeMap<String, Value>) -> laravel::Result<BTreeMap<String, Option<String>>> {
    if attributes.len() > 50 {
        invalid!(attributes => "Send at most 50 attributes.");
    }

    let mut values = BTreeMap::new();
    for (name, value) in attributes {
        if !ContactAttribute::is_valid_name(&name) {
            invalid!(attributes => "Attribute names use up to 50 small letters, numbers and underscores.");
        }

        let value = match value {
            Value::Null => None,
            Value::String(text) => Some(text.trim().to_owned()).filter(|text| !text.is_empty()),
            Value::Number(number) => Some(number.to_string()),
            Value::Bool(value) => Some(value.to_string()),
            _ => invalid!(format!("attributes.{name}") => "An attribute is text, a number, true, false or null."),
        };
        if value.as_ref().is_some_and(|value| value.chars().count() > 500) {
            invalid!(format!("attributes.{name}") => "An attribute has at most 500 characters.");
        }
        values.insert(name, value);
    }

    Ok(values)
}
