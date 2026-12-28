use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};

use crate::actions::{contacts, outgoing_webhooks};
use crate::http::handlers::contacts::ContactFilters;
use crate::models::{Company, CompanyPolicy, Contact, ContactList, Tag, User};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BulkAction {
    Delete,
    AddToList,
    MoveToList,
    RemoveFromList,
    AddTag,
    RemoveTag,
    Subscribe,
    Unsubscribe,
    Save,
}

/// Names the contacts to change by ID, or with `all`, as everyone the filters match.
#[laravel::input]
#[validate(authenticated)]
pub struct BulkActionForm {
    action: BulkAction,
    #[serde(default)]
    all: bool,
    #[serde(default)]
    #[validate(max_items(250))]
    contact_ids: Vec<i64>,
    #[serde(default)]
    filters: ContactFilters,
    contact_list_id: Option<i64>,
    tag_id: Option<i64>,
}

pub async fn store(
    company: Company,
    user: Authenticated<User>,
    Valid(input): Valid<BulkActionForm>,
) -> laravel::Result<Redirect> {
    if input.action == BulkAction::Delete {
        user.authorize(CompanyPolicy::manage, &company).await?;
    }

    let selected = if input.all {
        input.filters.apply(company.id)
    } else {
        ContactFilters::default()
            .apply(company.id)
            .filter(Contact::id.is_in(&input.contact_ids))
    };
    let contacts = selected.get().await?;
    if contacts.is_empty() {
        invalid!(contact_ids => "Select at least one contact.");
    }

    let ids: Vec<i64> = contacts.iter().map(|contact| contact.id).collect();
    db::transaction(async |_| {
        outgoing_webhooks::contact_changes(company.id, &ids, apply(&input, company.id, &ids)).await
    })
    .await?;

    if input.action == BulkAction::Delete {
        for picture in contacts.iter().filter_map(|contact| contact.picture_path.as_ref()) {
            storage::disk("public")?.delete(picture).await?;
        }
    }

    let count = contacts.len();
    let noun = if count == 1 { "contact" } else { "contacts" };
    let verb = if input.action == BulkAction::Delete {
        "deleted"
    } else {
        "updated"
    };
    inertia::flash("success", format!("{count} {noun} {verb}."))?;

    Ok(Redirect::back())
}

async fn apply(input: &BulkActionForm, company_id: i64, ids: &[i64]) -> laravel::Result<()> {
    // SQLite caps the number of bound values in one statement...
    for ids in ids.chunks(500) {
        let selected = Contact::query().filter(Contact::id.is_in(ids));

        match input.action {
            BulkAction::Delete => {
                selected.delete().await?;
            }
            BulkAction::AddToList => {
                contacts::add_to_lists(ids, &[list(input, company_id).await?.id]).await?;
            }
            BulkAction::MoveToList => {
                let target = list(input, company_id).await?;
                for other in ContactList::query()
                    .filter(ContactList::company_id.eq(company_id) & ContactList::id.ne(target.id))
                    .get()
                    .await?
                {
                    other.contacts().detach(ids).await?;
                }
                contacts::add_to_lists(ids, &[target.id]).await?;
            }
            BulkAction::RemoveFromList => {
                list(input, company_id).await?.contacts().detach(ids).await?;
            }
            BulkAction::AddTag => {
                contacts::add_tags(ids, &[tag(input, company_id).await?.id]).await?;
            }
            BulkAction::RemoveTag => {
                tag(input, company_id).await?.contacts().detach(ids).await?;
            }
            BulkAction::Subscribe => {
                update!(selected { subscribed: true }).await?;
            }
            BulkAction::Unsubscribe => {
                update!(selected { subscribed: false }).await?;
            }
            BulkAction::Save => {
                update!(selected { saved: true }).await?;
            }
        }
    }

    Ok(())
}

async fn list(input: &BulkActionForm, company_id: i64) -> laravel::Result<ContactList> {
    let id = input.contact_list_id.unwrap_or_default();

    match ContactList::first_where(ContactList::company_id.eq(company_id) & ContactList::id.eq(id)).await? {
        Some(list) => Ok(list),
        None => invalid!(contact_list_id => "Select a list."),
    }
}

async fn tag(input: &BulkActionForm, company_id: i64) -> laravel::Result<Tag> {
    let id = input.tag_id.unwrap_or_default();

    match Tag::first_where(Tag::company_id.eq(company_id) & Tag::id.eq(id)).await? {
        Some(tag) => Ok(tag),
        None => invalid!(tag_id => "Select a tag."),
    }
}
