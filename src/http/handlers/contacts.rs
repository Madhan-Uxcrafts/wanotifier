use laravel::inertia::{self, Page, props};
use laravel::model::{ModelList, create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{Company, Contact, ContactList, Tag};

#[laravel::query]
pub struct ContactFilters {
    #[default]
    #[validate(max_length(100))]
    search: String,
    list: Option<i64>,
    tag: Option<i64>,
}

#[laravel::input(fills = Contact)]
#[validate(authenticated)]
pub struct ContactForm {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(required, regex(r"\A\+?[0-9][0-9 ()-]{6,24}\z"))]
    phone: String,
    #[transform(lowercase)]
    #[validate(email, max_length(255))]
    email: Option<String>,
    #[serde(default)]
    subscribed: bool,
    #[fill(skip)]
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(ContactList::id, filter = ContactList::company_id.eq(route::<Company>()))))]
    list_ids: Vec<i64>,
    #[fill(skip)]
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(Tag::id, filter = Tag::company_id.eq(route::<Company>()))))]
    tag_ids: Vec<i64>,
}

pub async fn index(company: Company, Query(filters): Query<ContactFilters>) -> laravel::Result<Page> {
    let mut contacts = company.contacts().with((Contact::contact_lists, Contact::tags));

    if !filters.search.is_empty() {
        contacts = contacts.filter(Contact::name.contains(&filters.search) | Contact::phone.contains(&filters.search));
    }

    if let Some(list) = filters.list {
        contacts = contacts.has_where(Contact::contact_lists, ContactList::id.eq(list));
    }

    if let Some(tag) = filters.tag {
        contacts = contacts.has_where(Contact::tags, Tag::id.eq(tag));
    }

    let contacts = contacts
        .order_by(Contact::id.desc())
        .paginate(25)
        .await?
        .with_query_string();

    let lists = company.contact_lists().order_by(ContactList::name).get().await?;
    let tags = company.tags().order_by(Tag::name).get().await?;

    Ok(inertia::render(
        "Contacts/Index",
        props! { contacts, lists, tags, search => filters.search, list => filters.list, tag => filters.tag },
    ))
}

pub async fn create(company: Company) -> laravel::Result<Page> {
    let lists = company.contact_lists().order_by(ContactList::name).get().await?;
    let tags = company.tags().order_by(Tag::name).get().await?;

    Ok(inertia::render(
        "Contacts/Form",
        props! {
            contact => None::<Contact>,
            list_ids => Vec::<i64>::new(),
            tag_ids => Vec::<i64>::new(),
            lists,
            tags,
        },
    ))
}

pub async fn store(company: Company, Valid(input): Valid<ContactForm>) -> laravel::Result<Redirect> {
    let phone = unique_phone(&company, &input.phone, None).await?;

    let contact = create!(Contact {
        company: &company,
        phone: &phone,
        ..&input
    })
    .await?;
    contact.contact_lists().sync(&input.list_ids).await?;
    contact.tags().sync(&input.tag_ids).await?;

    inertia::flash("success", "Contact added.")?;

    Ok(redirect!(index, &company))
}

pub async fn edit(company: Company, contact: Contact) -> laravel::Result<Page> {
    let list_ids = contact.contact_lists().get().await?.keys();
    let tag_ids = contact.tags().get().await?.keys();
    let lists = company.contact_lists().order_by(ContactList::name).get().await?;
    let tags = company.tags().order_by(Tag::name).get().await?;

    Ok(inertia::render(
        "Contacts/Form",
        props! { contact, list_ids, tag_ids, lists, tags },
    ))
}

pub async fn update(
    company: Company,
    mut contact: Contact,
    Valid(input): Valid<ContactForm>,
) -> laravel::Result<Redirect> {
    let phone = unique_phone(&company, &input.phone, Some(contact.id)).await?;

    update!(contact {
        phone: &phone,
        ..&input
    })
    .await?;
    contact.contact_lists().sync(&input.list_ids).await?;
    contact.tags().sync(&input.tag_ids).await?;

    inertia::flash("success", "Contact updated.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(company: Company, contact: Contact) -> laravel::Result<Redirect> {
    contact.delete().await?;

    inertia::flash("success", "Contact deleted.")?;

    Ok(redirect!(index, &company))
}

async fn unique_phone(company: &Company, phone: &str, ignore: Option<i64>) -> laravel::Result<String> {
    let phone = Contact::normalize_phone(phone);

    let mut existing = company.contacts().filter(Contact::phone.eq(&phone));
    if let Some(id) = ignore {
        existing = existing.filter(Contact::id.ne(id));
    }

    if existing.exists().await? {
        invalid!(phone => "Another contact already has this phone number.");
    }

    Ok(phone)
}
