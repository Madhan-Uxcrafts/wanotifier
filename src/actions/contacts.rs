use std::collections::BTreeMap;

use laravel::db;
use laravel::model::{FoundOrCreated, create, update};

use crate::actions::outgoing_webhooks;
use crate::models::{Contact, ContactAttribute, ContactList, Tag};

/// What another system knows about a contact. A detail that is `None` stays as it is.
#[derive(Clone, Debug, Default)]
pub struct ContactDetails {
    /// Digits only, as `Contact::normalize_phone` returns it.
    pub phone: String,
    pub name: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: Option<String>,
    pub subscribed: Option<bool>,
    /// Names of lists and tags. New names are created.
    pub lists: Option<Vec<String>>,
    pub tags: Option<Vec<String>>,
    /// An attribute without a value is removed.
    pub attributes: Option<BTreeMap<String, Option<String>>>,
    /// Leaves only the given lists, tags and attributes on the contact, instead of adding them to what it has.
    pub replace: bool,
}

/// Adds the contact with this phone number, or updates it, and returns whether it is new.
pub async fn save(company_id: i64, details: &ContactDetails) -> laravel::Result<(Contact, bool)> {
    db::transaction(async |_| {
        let (name, last_name) = details.names(None);
        let saved = Contact::first_or_create(
            Contact::company_id.eq(company_id) & Contact::phone.eq(&details.phone),
            create!(Contact {
                name,
                last_name,
                email: &details.email,
                subscribed: details.subscribed.unwrap_or(true),
                ..
            }),
        )
        .found_or_created()
        .await?;

        match saved {
            FoundOrCreated::Created(contact) => {
                sync(&contact, details).await?;
                outgoing_webhooks::contact_created(&contact).await?;

                Ok((contact, true))
            }
            FoundOrCreated::Found(contact) => {
                let contact = outgoing_webhooks::contact_changes(company_id, &[contact.id], async {
                    change(contact.clone(), details).await
                })
                .await?;

                Ok((contact, false))
            }
        }
    })
    .await
}

async fn change(mut contact: Contact, details: &ContactDetails) -> laravel::Result<Contact> {
    let (name, last_name) = details.names(Some(&contact));
    let email = details.email.clone().or_else(|| contact.email.clone());
    let subscribed = details.subscribed.unwrap_or(contact.subscribed);

    update!(contact {
        name,
        last_name,
        email,
        subscribed,
        saved: true,
    })
    .await?;
    sync(&contact, details).await?;

    Ok(contact)
}

async fn sync(contact: &Contact, details: &ContactDetails) -> laravel::Result<()> {
    if let Some(names) = &details.lists {
        let mut ids = Vec::new();
        for name in names {
            ids.push(list_named(contact.company_id, name).await?.id);
        }

        if details.replace {
            set_lists(contact, &ids).await?;
        } else {
            add_to_lists(&[contact.id], &ids).await?;
        }
    }
    if !contact.contact_lists().exists().await? {
        let list = ContactList::default_for(contact.company_id).await?;
        add_to_lists(&[contact.id], &[list.id]).await?;
    }

    if let Some(names) = &details.tags {
        let mut ids = Vec::new();
        for name in names {
            ids.push(tag_named(contact.company_id, name).await?.id);
        }

        if details.replace {
            set_tags(contact, &ids).await?;
        } else {
            add_tags(&[contact.id], &ids).await?;
        }
    }

    if let Some(attributes) = &details.attributes {
        if details.replace {
            contact.custom_attributes().delete().await?;
        }

        for (name, value) in attributes {
            let attribute = ContactAttribute::contact_id.eq(contact.id) & ContactAttribute::name.eq(name);

            match value {
                Some(value) => {
                    ContactAttribute::update_or_create(attribute, create!(ContactAttribute { value, .. })).await?;
                }
                None => {
                    ContactAttribute::query().filter(attribute).delete().await?;
                }
            }
        }
    }

    Ok(())
}

/// Tags the contacts. Unlike `attach_missing`, it doesn't fail when another request adds the same tag at the same time.
pub async fn add_tags(contact_ids: &[i64], tag_ids: &[i64]) -> laravel::Result<()> {
    let contact_ids = in_order(contact_ids);
    for tag_id in in_order(tag_ids) {
        let rows: Vec<_> = contact_ids
            .iter()
            .map(|contact_id| db::values! { contact_id: *contact_id, tag_id: tag_id })
            .collect();
        db::table("contact_tag").insert_or_ignore(rows).await?;
    }

    Ok(())
}

/// Adds the contacts to the lists, like `add_tags`.
pub async fn add_to_lists(contact_ids: &[i64], list_ids: &[i64]) -> laravel::Result<()> {
    let contact_ids = in_order(contact_ids);
    for list_id in in_order(list_ids) {
        let rows: Vec<_> = contact_ids
            .iter()
            .map(|contact_id| db::values! { contact_id: *contact_id, contact_list_id: list_id })
            .collect();
        db::table("contact_contact_list").insert_or_ignore(rows).await?;
    }

    Ok(())
}

/// Two requests that add the same rows in a different order would wait for each other forever.
fn in_order(ids: &[i64]) -> Vec<i64> {
    let mut ids = ids.to_vec();
    ids.sort_unstable();

    ids
}

/// Leaves the contact with only these tags.
pub async fn set_tags(contact: &Contact, tag_ids: &[i64]) -> laravel::Result<()> {
    add_tags(&[contact.id], tag_ids).await?;
    contact.tags().sync(tag_ids).await?;

    Ok(())
}

/// Leaves the contact in only these lists.
pub async fn set_lists(contact: &Contact, list_ids: &[i64]) -> laravel::Result<()> {
    add_to_lists(&[contact.id], list_ids).await?;
    contact.contact_lists().sync(list_ids).await?;

    Ok(())
}

async fn list_named(company_id: i64, name: &str) -> laravel::Result<ContactList> {
    ContactList::first_or_create(
        ContactList::company_id.eq(company_id) & ContactList::name.eq(name),
        create!(ContactList { .. }),
    )
    .await
}

async fn tag_named(company_id: i64, name: &str) -> laravel::Result<Tag> {
    Tag::first_or_create(
        Tag::company_id.eq(company_id) & Tag::name.eq(name),
        create!(Tag { color: "slate", .. }),
    )
    .await
}

impl ContactDetails {
    /// The full name and the last name to store, which fall back to what the contact has, and then to the number.
    fn names(&self, contact: Option<&Contact>) -> (String, Option<String>) {
        let current = contact.map(|contact| contact.name.clone());
        let current_last_name = contact.and_then(|contact| contact.last_name.clone());

        let (name, last_name) = if self.first_name.is_some() || self.last_name.is_some() {
            let first_name = self
                .first_name
                .as_deref()
                .or(self.name.as_deref())
                .or(contact.map(Contact::first_name))
                .unwrap_or_default();
            let last_name = self.last_name.clone().or(current_last_name);

            (Contact::full_name(first_name, last_name.as_deref()), last_name)
        } else if let Some(name) = &self.name {
            let last_name = current_last_name.filter(|last_name| name.ends_with(&format!(" {last_name}")));

            (name.clone(), last_name)
        } else {
            (current.unwrap_or_default(), current_last_name)
        };

        (if name.is_empty() { self.phone.clone() } else { name }, last_name)
    }
}
