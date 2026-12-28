use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::http::handlers::contacts::lists_in;
use crate::models::{Company, ContactList, SegmentField, Sequence, SmartSegment};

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
    let lists = lists_in(company.id).await?;

    Ok(inertia::render("ContactLists/Index", props! { lists }))
}

pub async fn store(company: Company, Valid(input): Valid<NewContactList>) -> laravel::Result<Redirect> {
    create!(ContactList {
        company: &company,
        ..input
    })
    .await?;

    inertia::flash("success", "List created.")?;

    Ok(Redirect::back())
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
    if list.is_default {
        inertia::flash("error", "The default list can't be deleted.")?;
        return Ok(redirect!(index, &company));
    }

    if let Some(segment) = SmartSegment::using(company.id, SegmentField::List, list.id).await? {
        inertia::flash(
            "error",
            format!("The smart segment “{}” uses this list. Change it first.", segment.name),
        )?;
        return Ok(redirect!(index, &company));
    }

    if let Some(sequence) = Sequence::using(company.id, SegmentField::List, list.id).await? {
        inertia::flash(
            "error",
            format!("The sequence “{}” uses this list. Change it first.", sequence.name),
        )?;
        return Ok(redirect!(index, &company));
    }

    list.delete().await?;

    inertia::flash("success", "List deleted. Its contacts were kept.")?;

    Ok(redirect!(index, &company))
}
