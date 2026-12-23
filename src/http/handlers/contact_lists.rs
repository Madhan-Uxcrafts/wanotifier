use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::ContactList;

#[laravel::input(fills = ContactList)]
#[validate(authenticated)]
pub struct NewContactList {
    #[validate(required, max_length(255), unique(ContactList::name))]
    name: String,
}

#[laravel::input(fills = ContactList)]
#[validate(authenticated)]
pub struct EditContactList {
    #[validate(required, max_length(255), unique(ContactList::name, ignore = route))]
    name: String,
}

pub async fn index() -> laravel::Result<Page> {
    let lists = ContactList::query()
        .with_count(ContactList::contacts)
        .order_by(ContactList::name)
        .get()
        .await?;

    Ok(inertia::render("ContactLists/Index", props! { lists }))
}

pub async fn store(Valid(input): Valid<NewContactList>) -> laravel::Result<Redirect> {
    create!(ContactList { ..input }).await?;

    inertia::flash("success", "List created.")?;

    Ok(redirect!(index))
}

pub async fn update(mut list: ContactList, Valid(input): Valid<EditContactList>) -> laravel::Result<Redirect> {
    update!(list { ..input }).await?;

    inertia::flash("success", "List renamed.")?;

    Ok(redirect!(index))
}

pub async fn destroy(list: ContactList) -> laravel::Result<Redirect> {
    list.delete().await?;

    inertia::flash("success", "List deleted. Its contacts were kept.")?;

    Ok(redirect!(index))
}
