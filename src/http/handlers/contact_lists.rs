use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{Company, ContactList};

#[laravel::input(fills = ContactList)]
#[validate(authenticated)]
pub struct NewContactList {
    #[validate(required, max_length(255), unique(ContactList::name, filter = ContactList::company_id.eq(route::<Company>())))]
    name: String,
}

#[laravel::input(fills = ContactList)]
#[validate(authenticated)]
pub struct EditContactList {
    #[validate(required, max_length(255), unique(ContactList::name, ignore = route, filter = ContactList::company_id.eq(route::<Company>())))]
    name: String,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let lists = company
        .contact_lists()
        .with_count(ContactList::contacts)
        .order_by(ContactList::name)
        .get()
        .await?;

    Ok(inertia::render("ContactLists/Index", props! { lists }))
}

pub async fn store(company: Company, Valid(input): Valid<NewContactList>) -> laravel::Result<Redirect> {
    create!(ContactList {
        company: &company,
        ..input
    })
    .await?;

    inertia::flash("success", "List created.")?;

    Ok(redirect!(index, &company))
}

pub async fn update(
    company: Company,
    mut list: ContactList,
    Valid(input): Valid<EditContactList>,
) -> laravel::Result<Redirect> {
    update!(list { ..input }).await?;

    inertia::flash("success", "List renamed.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(company: Company, list: ContactList) -> laravel::Result<Redirect> {
    list.delete().await?;

    inertia::flash("success", "List deleted. Its contacts were kept.")?;

    Ok(redirect!(index, &company))
}
