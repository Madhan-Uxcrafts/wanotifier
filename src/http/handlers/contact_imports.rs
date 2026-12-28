use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::model::{ModelList, row};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::contacts;
use crate::models::{Company, Contact, ContactList};

#[laravel::input]
#[validate(authenticated)]
pub struct ContactImport {
    #[validate(required, extensions("csv", "txt"), max_kilobytes(2048))]
    file: UploadedFile,
    #[validate(exists(ContactList::id, filter = ContactList::company_id.eq(route::<Company>())))]
    contact_list_id: Option<i64>,
}

struct Row {
    name: String,
    phone: String,
    email: Option<String>,
}

pub async fn create(company: Company) -> laravel::Result<Page> {
    let lists = company.contact_lists().order_by(ContactList::name).get().await?;

    Ok(inertia::render("Contacts/Import", props! { lists }))
}

pub async fn store(company: Company, Valid(form): Valid<ContactImport>) -> laravel::Result<Redirect> {
    let bytes = form.file.bytes().await?;
    let rows = parse(&String::from_utf8_lossy(&bytes));

    if rows.is_empty() {
        invalid!(file => "No rows with a name and phone number were found in this file.");
    }

    let phones: Vec<String> = rows.iter().map(|row| row.phone.clone()).collect();
    let imported = rows.len();

    Contact::upsert(
        rows.into_iter().map(|row| {
            row!(Contact {
                company_id: company.id,
                name: row.name,
                phone: row.phone,
                email: row.email
            })
        }),
        (Contact::company_id, Contact::phone),
        [Contact::name],
    )
    .await?;

    if let Some(list_id) = form.contact_list_id {
        let list = ContactList::find_or_fail(list_id).await?;
        let contacts = company.contacts().filter(Contact::phone.is_in(phones)).get().await?;

        list.contacts().attach_missing(contacts.keys()).await?;
    }

    inertia::flash("success", format!("Imported {imported} contacts."))?;

    Ok(redirect!(contacts::index, &company))
}

/// Reads `name,phone[,email]` lines, skipping a header row and any line without a usable phone number...
fn parse(contents: &str) -> Vec<Row> {
    contents
        .lines()
        .filter_map(|line| {
            let mut columns = line.split(',').map(|column| column.trim().trim_matches('"'));
            let name = columns.next()?.to_owned();
            let phone = Contact::normalize_phone(columns.next()?);
            let email = columns
                .next()
                .filter(|email| email.contains('@'))
                .map(str::to_lowercase);

            (!name.is_empty() && (7..=20).contains(&phone.len())).then_some(Row { name, phone, email })
        })
        .collect()
}
