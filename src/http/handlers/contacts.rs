use laravel::db::{Builder, Condition, col};
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::invalid;

use crate::actions::{contacts, outgoing_webhooks};
use crate::models::{Company, Contact, ContactAttribute, ContactList, MessageTemplate, Tag};

#[laravel::query]
#[derive(Clone, Default)]
pub struct ContactFilters {
    #[validate(max_length(100))]
    pub search: Option<String>,
    pub list: Option<i64>,
    #[default]
    pub tags: Vec<i64>,
    pub subscribed: Option<bool>,
    pub saved: Option<bool>,
}

#[laravel::query]
pub struct ContactTable {
    #[validate(one_of(["status", "created", "modified"]))]
    sort: Option<String>,
    #[validate(one_of(["asc", "desc"]))]
    direction: Option<String>,
    #[validate(min_value(10), max_value(250))]
    per_page: Option<u64>,
}

#[laravel::input(fills = Contact)]
#[validate(authenticated)]
pub struct ContactForm {
    #[fill(skip)]
    #[validate(required, max_length(120))]
    first_name: String,
    #[validate(max_length(120))]
    last_name: Option<String>,
    #[validate(regex(r"\A\+?[0-9][0-9 ()-]{6,24}\z"))]
    phone: Option<String>,
    #[transform(lowercase)]
    #[validate(email, max_length(255))]
    email: Option<String>,
    #[serde(default)]
    subscribed: bool,
    #[fill(skip)]
    #[validate(image, mimes("jpg", "png"), max_kilobytes(5120))]
    picture: Option<UploadedFile>,
    #[fill(skip)]
    #[serde(default)]
    remove_picture: bool,
    #[fill(skip)]
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(ContactList::id, filter = ContactList::company_id.eq(route::<Company>()))))]
    list_ids: Vec<i64>,
    #[fill(skip)]
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(Tag::id, filter = Tag::company_id.eq(route::<Company>()))))]
    tag_ids: Vec<i64>,
    #[fill(skip)]
    #[serde(default)]
    #[validate(max_items(50))]
    attributes: Vec<AttributeForm>,
}

#[laravel::input]
pub struct AttributeForm {
    #[validate(required, max_length(50), regex(r"\A[a-z0-9_]+\z"))]
    name: String,
    #[validate(required, max_length(500))]
    value: String,
}

impl ContactFilters {
    pub fn apply(&self, company_id: i64) -> Builder<Contact> {
        let mut contacts = Contact::query().filter(Contact::company_id.eq(company_id));

        if let Some(search) = &self.search {
            let mut matches =
                Contact::name.contains(search) | Contact::email.contains(search) | username_contains(search);
            // "Batch 2" is not a phone number, and bulk actions change everyone who matches...
            let digits = Contact::normalize_phone(search);
            if digits.len() >= 3 && search.chars().all(|c| c.is_ascii_digit() || " +()-.".contains(c)) {
                matches |= Contact::phone.contains(&digits);
            }

            contacts = contacts.filter(matches);
        }

        if let Some(list) = self.list {
            contacts = contacts.has_where(Contact::contact_lists, ContactList::id.eq(list));
        }

        if !self.tags.is_empty() {
            contacts = contacts.has_where(Contact::tags, Tag::id.is_in(&self.tags));
        }

        contacts
            .when_some(self.subscribed, |query, subscribed| {
                query.filter(Contact::subscribed.eq(subscribed))
            })
            .when_some(self.saved, |query, saved| query.filter(Contact::saved.eq(saved)))
    }
}

pub async fn index(
    company: Company,
    Query(filters): Query<ContactFilters>,
    Query(table): Query<ContactTable>,
) -> laravel::Result<Page> {
    let sort = table.sort.unwrap_or_else(|| "modified".to_owned());
    let direction = table.direction.unwrap_or_else(|| "desc".to_owned());
    let per_page = table.per_page.unwrap_or(10);

    let column = match sort.as_str() {
        "status" => col("contacts.subscribed"),
        "created" => col("contacts.created_at"),
        _ => col("contacts.updated_at"),
    };
    let (column, tie_breaker) = if direction == "asc" {
        (column.asc(), Contact::id.asc())
    } else {
        (column.desc(), Contact::id.desc())
    };

    let contacts = filters
        .apply(company.id)
        .with((Contact::contact_lists, Contact::tags, Contact::custom_attributes))
        .order_by(column)
        .order_by(tie_breaker)
        .paginate(per_page)
        .await?
        .with_query_string();
    let total = company.contacts().count().await?;
    let templates = company
        .message_templates()
        .filter(MessageTemplate::is_approved())
        .order_by(MessageTemplate::name)
        .get()
        .await?;

    Ok(inertia::render(
        "Contacts/Index",
        props! {
            contacts,
            total,
            templates,
            lists => lists_in(company.id).await?,
            tags => tags_in(company.id).await?,
            attribute_names => ContactAttribute::names_for(company.id).await?,
            filters => props! {
                search => filters.search.unwrap_or_default(),
                list => filters.list,
                tags => filters.tags,
                subscribed => filters.subscribed,
                saved => filters.saved,
                sort,
                direction,
                per_page,
            },
        },
    ))
}

pub async fn store(company: Company, Valid(input): Valid<ContactForm>) -> laravel::Result<Redirect> {
    let phone = unique_phone(&company, input.phone.as_deref(), None).await?;
    let picture_path = match &input.picture {
        Some(picture) => Some(picture.store("contact-pictures").disk("public").await?),
        None => None,
    };

    let contact = create!(Contact {
        company: &company,
        name: Contact::full_name(&input.first_name, input.last_name.as_deref()),
        phone: &phone,
        picture_path,
        ..&input
    })
    .await?;
    sync_details(&contact, &input).await?;
    outgoing_webhooks::contact_created(&contact).await?;

    inertia::flash("success", "Contact added.")?;

    Ok(redirect!(index, &company))
}

pub async fn edit(company: Company, contact: Contact) -> laravel::Result<Page> {
    let contact = Contact::query()
        .with((Contact::contact_lists, Contact::tags, Contact::custom_attributes))
        .find_or_fail(contact.id)
        .await?;

    Ok(inertia::render(
        "Contacts/Edit",
        props! {
            contact,
            lists => lists_in(company.id).await?,
            tags => tags_in(company.id).await?,
            attribute_names => ContactAttribute::names_for(company.id).await?,
        },
    ))
}

pub async fn update(
    company: Company,
    mut contact: Contact,
    Valid(input): Valid<ContactForm>,
) -> laravel::Result<Redirect> {
    let phone = unique_phone(&company, input.phone.as_deref(), Some(&contact)).await?;
    let old_picture = contact.picture_path.clone();
    let picture_path = match &input.picture {
        Some(picture) => Some(picture.store("contact-pictures").disk("public").await?),
        None if input.remove_picture => None,
        None => old_picture.clone(),
    };

    outgoing_webhooks::contact_changes(company.id, &[contact.id], async {
        update!(contact {
            name: Contact::full_name(&input.first_name, input.last_name.as_deref()),
            phone: &phone,
            picture_path: &picture_path,
            saved: true,
            updated_at: laravel::now(),
            ..&input
        })
        .await?;

        sync_details(&contact, &input).await
    })
    .await?;

    if let Some(old_picture) = old_picture.filter(|path| picture_path.as_ref() != Some(path)) {
        storage::disk("public")?.delete(&old_picture).await?;
    }

    inertia::flash("success", "Contact updated.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(company: Company, contact: Contact) -> laravel::Result<Redirect> {
    let picture_path = contact.picture_path.clone();
    contact.delete().await?;

    if let Some(picture) = picture_path {
        storage::disk("public")?.delete(&picture).await?;
    }

    inertia::flash("success", "Contact deleted.")?;

    Ok(redirect!(index, &company))
}

async fn sync_details(contact: &Contact, input: &ContactForm) -> laravel::Result<()> {
    let mut list_ids = input.list_ids.clone();
    if list_ids.is_empty() {
        list_ids.push(ContactList::default_for(contact.company_id).await?.id);
    }

    contacts::set_lists(contact, &list_ids).await?;
    contacts::set_tags(contact, &input.tag_ids).await?;

    contact.custom_attributes().delete().await?;
    for attribute in &input.attributes {
        ContactAttribute::update_or_create(
            ContactAttribute::contact_id.eq(contact.id) & ContactAttribute::name.eq(&attribute.name),
            create!(ContactAttribute {
                value: &attribute.value,
                ..
            }),
        )
        .await?;
    }

    Ok(())
}

/// Usernames are shown with an @ in front, so people search for them that way too.
pub(super) fn username_contains(search: &str) -> Condition {
    Contact::username.contains(match search.strip_prefix('@') {
        None | Some("") => search,
        Some(username) => username,
    })
}

pub(super) async fn lists_in(company_id: i64) -> laravel::Result<Vec<ContactList>> {
    ContactList::query()
        .filter(ContactList::company_id.eq(company_id))
        .with_count(ContactList::contacts)
        .order_by(ContactList::name)
        .get()
        .await
}

pub(super) async fn tags_in(company_id: i64) -> laravel::Result<Vec<Tag>> {
    Tag::query()
        .filter(Tag::company_id.eq(company_id))
        .with_count(Tag::contacts)
        .order_by(Tag::name)
        .get()
        .await
}

/// Only someone who wrote without a number can be without one.
async fn unique_phone(
    company: &Company,
    phone: Option<&str>,
    contact: Option<&Contact>,
) -> laravel::Result<Option<String>> {
    let phone = Contact::normalize_phone(phone.unwrap_or_default());
    if phone.is_empty() && contact.is_some_and(|contact| contact.wa_user_id.is_some()) {
        return Ok(None);
    }
    if !Contact::PHONE_DIGITS.contains(&phone.len()) {
        invalid!(phone => "Enter the full number, with 7 to 20 digits.");
    }

    let mut existing = company.contacts().filter(Contact::phone.eq(&phone));
    if let Some(contact) = contact {
        existing = existing.filter(Contact::id.ne(contact.id));
    }

    if existing.exists().await? {
        invalid!(phone => "Another contact already has this phone number.");
    }

    Ok(Some(phone))
}
