use laravel::http::Download;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use laravel::time::Timestamp;

use crate::http::handlers::campaigns::ResultFilters;
use crate::http::handlers::contact_exports::inert;
use crate::models::{Campaign, Company, Message};

/// Excel reads a file as UTF-8 only when it starts with this...
pub(super) const BYTE_ORDER_MARK: &[u8] = "\u{feff}".as_bytes();

pub async fn show(
    company: Company,
    campaign: Campaign,
    Query(filters): Query<ResultFilters>,
) -> laravel::Result<Download> {
    let mut csv = csv::Writer::from_writer(BYTE_ORDER_MARK.to_vec());
    csv.write_record([
        "name",
        "whatsapp_number",
        "status",
        "attempts",
        "error",
        "next_retry",
        "queued_at",
        "updated_at",
    ])?;

    let local =
        |at: Timestamp| -> laravel::Result<String> { Ok(at.in_tz(&company.timezone)?.format("%Y-%m-%d %H:%M:%S")) };
    let mut messages = filters.apply(&campaign).with(Message::contact).lazy_by_id(500);
    while let Some(message) = messages.try_next().await? {
        let row = [
            message.contact.name.clone(),
            message.contact.phone.clone().unwrap_or_default(),
            serde_json::to_value(message.status)?
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            message.attempts.to_string(),
            message.error.clone().unwrap_or_default(),
            message.retry_at.map(local).transpose()?.unwrap_or_default(),
            local(message.created_at)?,
            local(message.updated_at)?,
        ];
        csv.write_record(row.map(inert))?;
    }

    Ok(Download::new(
        format!("broadcast-{}.csv", campaign.id),
        csv.into_inner()?,
    ))
}
