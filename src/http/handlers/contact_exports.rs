use std::collections::BTreeMap;

use laravel::http::Download;
use laravel::prelude::*;

use crate::http::handlers::contacts::ContactFilters;
use crate::models::{Company, Contact, ContactAttribute};

#[laravel::query]
pub struct ExportOptions {
    list: Option<i64>,
}

pub async fn show(company: Company, Query(options): Query<ExportOptions>) -> laravel::Result<Download> {
    let attribute_names = ContactAttribute::names_for(company.id).await?;
    let filters = ContactFilters {
        list: options.list,
        ..ContactFilters::default()
    };
    let contacts = filters
        .apply(company.id)
        .with((Contact::contact_lists, Contact::tags, Contact::custom_attributes))
        .order_by(Contact::id)
        .get()
        .await?;

    let mut csv = csv::Writer::from_writer(Vec::new());
    let columns = [
        "first_name",
        "last_name",
        "whatsapp_number",
        "email",
        "status",
        "lists",
        "tags",
    ];
    csv.write_record(columns.into_iter().chain(attribute_names.iter().map(String::as_str)))?;

    for contact in &contacts {
        let attributes: BTreeMap<&str, &str> = contact
            .custom_attributes
            .iter()
            .map(|attribute| (attribute.name.as_str(), attribute.value.as_str()))
            .collect();
        let lists: Vec<&str> = contact.contact_lists.iter().map(|list| list.name.as_str()).collect();
        let tags: Vec<&str> = contact.tags.iter().map(|tag| tag.name.as_str()).collect();
        let status = if contact.subscribed {
            "subscribed"
        } else {
            "unsubscribed"
        };

        let details = [
            contact.first_name().to_owned(),
            contact.last_name.clone().unwrap_or_default(),
            contact.phone.clone().unwrap_or_default(),
            contact.email.clone().unwrap_or_default(),
            status.to_owned(),
            lists.join(", "),
            tags.join(", "),
        ];
        let values = attribute_names
            .iter()
            .map(|name| attributes.get(name.as_str()).copied().unwrap_or_default().to_owned());

        csv.write_record(details.into_iter().chain(values).map(inert))?;
    }

    Ok(Download::new("contacts.csv", csv.into_inner()?))
}

/// Contacts choose their own WhatsApp names, so a leading `=` or similar must not run as a spreadsheet formula...
pub(super) fn inert(cell: String) -> String {
    if cell.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{cell}")
    } else {
        cell
    }
}
