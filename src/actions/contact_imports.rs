use std::collections::BTreeMap;

use csv::{ReaderBuilder, StringRecord};
use laravel::db;
use laravel::model::{create, update};
use laravel::storage;

use crate::actions::{contacts, sequences};
use crate::models::{Contact, ContactAttribute, ContactImport, ContactList, ImportColumn, ImportStatus, Tag};

pub const MAX_BYTES: u64 = 16 * 1024 * 1024;
const CHUNK: usize = 200;
const ATTRIBUTE_PREFIX: &str = "attribute:";

struct Sheet {
    columns: Vec<ImportColumn>,
    rows: Vec<StringRecord>,
}

#[derive(Default)]
struct Row {
    first_name: Option<String>,
    last_name: Option<String>,
    phone: String,
    email: Option<String>,
    attributes: BTreeMap<String, String>,
}

/// Returns the sheet's columns, each with the first value found in it, and how many rows follow the header.
pub fn preview(bytes: &[u8]) -> (Vec<ImportColumn>, usize) {
    let sheet = Sheet::read(bytes);

    (sheet.columns, sheet.rows.len())
}

/// Checks a mapping, where each sheet column names a contact field, `attribute:<name>`, or nothing to skip it.
pub fn mapping_error(mapping: &[String], columns: usize) -> Option<&'static str> {
    if mapping.len() != columns {
        return Some("Choose a contact field, or skip, for every column.");
    }

    let mapped: Vec<&String> = mapping.iter().filter(|target| !target.is_empty()).collect();
    if !mapped.iter().all(|target| is_target(target)) {
        return Some("Attribute names may only use small letters, numbers and underscores.");
    }

    let mut distinct = mapped.clone();
    distinct.sort();
    distinct.dedup();
    if distinct.len() != mapped.len() {
        return Some("Two columns can't fill the same contact field.");
    }

    (!mapped.iter().any(|target| *target == "phone")).then_some("Choose which column holds the WhatsApp number.")
}

/// Saves every row with a usable number. Existing contacts keep their status and any detail the sheet leaves blank.
pub async fn run(mut import: ContactImport) -> laravel::Result<()> {
    let bytes = storage::get_with_limit(&import.path, MAX_BYTES).await?;
    let rows = Sheet::read(&bytes).rows;

    let list = match import.contact_list_id {
        Some(id) => ContactList::find_or_fail(id).await?,
        None => ContactList::default_for(import.company_id).await?,
    };
    let tag_ids = Tag::ids_in(import.company_id, &import.tag_ids).await?;

    update!(import {
        status: ImportStatus::Processing,
        started_at: laravel::now(),
        total: i64::try_from(rows.len())?,
        processed: 0,
        skipped: 0,
    })
    .await?;

    for chunk in rows.chunks(CHUNK) {
        let contacts: Vec<Row> = chunk
            .iter()
            .filter_map(|record| Row::read(record, &import.mapping))
            .collect();
        let phones: Vec<String> = contacts.iter().map(|row| row.phone.clone()).collect();

        db::transaction(async |_| {
            Box::pin(sequences::import(import.company_id, &phones, async {
                let mut saved = Vec::with_capacity(contacts.len());
                for row in contacts {
                    let contact = save(&import, row).await?;
                    contacts::add_to_lists(&[contact.id], &[list.id]).await?;
                    contacts::add_tags(&[contact.id], &tag_ids).await?;
                    saved.push(contact.id);
                }

                Ok(saved)
            }))
            .await
        })
        .await?;

        let processed = import.processed + i64::try_from(chunk.len())?;
        let skipped = import.skipped + i64::try_from(chunk.len() - phones.len())?;
        update!(import { processed, skipped }).await?;
    }

    storage::delete(&import.path).await?;
    update!(import {
        status: ImportStatus::Completed,
        finished_at: laravel::now()
    })
    .await?;

    Ok(())
}

async fn save(import: &ContactImport, row: Row) -> laravel::Result<Contact> {
    let existing =
        Contact::first_where(Contact::company_id.eq(import.company_id) & Contact::phone.eq(&row.phone)).await?;

    let contact = match existing {
        Some(mut contact) => {
            let (name, last_name) = match (&row.first_name, &row.last_name) {
                (None, None) => (contact.name.clone(), contact.last_name.clone()),
                (first_name, last_name) => {
                    let first_name = first_name.clone().unwrap_or_else(|| contact.first_name().to_owned());
                    let last_name = last_name.clone().or_else(|| contact.last_name.clone());

                    (Contact::full_name(&first_name, last_name.as_deref()), last_name)
                }
            };
            let email = row.email.or_else(|| contact.email.clone());

            update!(contact {
                name,
                last_name,
                email,
                saved: true
            })
            .await?;
            contact
        }
        None => {
            let name = Contact::full_name(row.first_name.as_deref().unwrap_or_default(), row.last_name.as_deref());
            let name = if name.is_empty() { row.phone.clone() } else { name };

            create!(Contact {
                company_id: import.company_id,
                name,
                last_name: row.last_name,
                phone: &row.phone,
                email: row.email,
                subscribed: import.subscribed,
            })
            .await?
        }
    };

    for (name, value) in row.attributes {
        ContactAttribute::update_or_create(
            ContactAttribute::contact_id.eq(contact.id) & ContactAttribute::name.eq(name),
            create!(ContactAttribute { value, .. }),
        )
        .await?;
    }

    Ok(contact)
}

fn is_target(target: &str) -> bool {
    match target.strip_prefix(ATTRIBUTE_PREFIX) {
        Some(name) => ContactAttribute::is_valid_name(name),
        None => matches!(target, "first_name" | "last_name" | "phone" | "email"),
    }
}

impl Sheet {
    fn read(bytes: &[u8]) -> Sheet {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let mut reader = ReaderBuilder::new()
            .flexible(true)
            .has_headers(false)
            .from_reader(bytes);

        let mut records = std::iter::from_fn(|| {
            let mut record = csv::ByteRecord::new();
            matches!(reader.read_byte_record(&mut record), Ok(true)).then(|| {
                record
                    .iter()
                    .map(|cell| String::from_utf8_lossy(cell).trim().to_owned())
                    .collect::<StringRecord>()
            })
        });

        let header = records.next().unwrap_or_default();
        let rows: Vec<StringRecord> = records.filter(|row| row.iter().any(|cell| !cell.is_empty())).collect();
        let columns = header
            .iter()
            .enumerate()
            .map(|(index, name)| ImportColumn {
                name: name.to_owned(),
                sample: rows
                    .iter()
                    .filter_map(|row| row.get(index))
                    .find(|cell| !cell.is_empty())
                    .map(|cell| cell.chars().take(100).collect())
                    .unwrap_or_default(),
            })
            .collect();

        Sheet { columns, rows }
    }
}

impl Row {
    fn read(record: &StringRecord, mapping: &[String]) -> Option<Row> {
        let mut row = Row::default();

        for (cell, target) in record.iter().zip(mapping).filter(|(cell, _)| !cell.is_empty()) {
            let text = |limit| cell.chars().take(limit).collect::<String>();

            match target.as_str() {
                "first_name" => row.first_name = Some(text(120)),
                "last_name" => row.last_name = Some(text(120)),
                "phone" => row.phone = Contact::normalize_phone(cell),
                "email" => row.email = cell.contains('@').then(|| text(255).to_lowercase()),
                target => {
                    if let Some(name) = target.strip_prefix(ATTRIBUTE_PREFIX) {
                        row.attributes.insert(name.to_owned(), text(500));
                    }
                }
            }
        }

        Contact::PHONE_DIGITS.contains(&row.phone.len()).then_some(row)
    }
}
