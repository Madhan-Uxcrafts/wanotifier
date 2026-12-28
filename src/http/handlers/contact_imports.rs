use laravel::db::Json;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::contact_imports::{mapping_error, preview};
use crate::http::handlers::contacts::{lists_in, tags_in};
use crate::jobs::ImportContacts;
use crate::models::{Company, ContactAttribute, ContactImport, ContactList, ImportStatus, Tag};

#[laravel::input]
#[validate(authenticated)]
pub struct NewContactImport {
    #[validate(required, extensions("csv", "txt"), max_kilobytes(16384))]
    file: UploadedFile,
    #[validate(required, exists(ContactList::id, filter = ContactList::company_id.eq(route::<Company>())))]
    contact_list_id: i64,
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(Tag::id, filter = Tag::company_id.eq(route::<Company>()))))]
    tag_ids: Vec<i64>,
    #[serde(default)]
    subscribed: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ImportMapping {
    #[validate(required, max_items(200), each(max_length(70)))]
    mapping: Vec<Option<String>>,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let imports = company
        .contact_imports()
        .filter(ContactImport::status.ne(ImportStatus::Draft))
        .order_by(ContactImport::id.desc())
        .paginate(10)
        .await?;
    let total = company.contacts().count().await?;

    Ok(inertia::render(
        "ContactImports/Index",
        props! {
            imports,
            total,
            lists => lists_in(company.id).await?,
            tags => tags_in(company.id).await?,
        },
    ))
}

pub async fn store(company: Company, Valid(form): Valid<NewContactImport>) -> laravel::Result<Redirect> {
    let (columns, total) = preview(&form.file.bytes().await?);
    if total == 0 {
        invalid!(file => "This file has no rows below its header.");
    }

    let import = create!(ContactImport {
        company: &company,
        contact_list_id: form.contact_list_id,
        tag_ids: Json(form.tag_ids),
        subscribed: form.subscribed,
        path: form.file.store("contact-imports").await?,
        mapping: Json(vec![String::new(); columns.len()]),
        columns: Json(columns),
        total: i64::try_from(total)?,
    })
    .await?;

    Ok(redirect!(edit, &company, &import))
}

pub async fn edit(company: Company, contact_import: ContactImport) -> laravel::Result<Page> {
    if contact_import.status != ImportStatus::Draft {
        return Err(laravel::abort(404));
    }

    let attribute_names = ContactAttribute::names_for(company.id).await?;

    Ok(inertia::render(
        "ContactImports/Edit",
        props! { contact_import, attribute_names },
    ))
}

pub async fn update(
    company: Company,
    mut contact_import: ContactImport,
    Valid(input): Valid<ImportMapping>,
) -> laravel::Result<Redirect> {
    if contact_import.status != ImportStatus::Draft {
        return Err(laravel::abort(404));
    }
    let mapping: Vec<String> = input.mapping.into_iter().map(Option::unwrap_or_default).collect();
    if let Some(error) = mapping_error(&mapping, contact_import.columns.len()) {
        invalid!(mapping => error);
    }

    update!(contact_import {
        mapping: Json(mapping),
        status: ImportStatus::Queued
    })
    .await?;
    ImportContacts { contact_import }.dispatch().await?;

    inertia::flash("success", "Import started. Its progress shows under Import history.")?;

    Ok(redirect!(index, &company))
}
