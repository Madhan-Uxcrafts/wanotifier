use laravel::db::{self, Json};
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Company, ContactList};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ImportStatus {
    Draft,
    Queued,
    Processing,
    Completed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, db::Json)]
pub struct ImportColumn {
    pub name: String,
    pub sample: String,
}

/// An uploaded CSV file, which waits as a draft until someone maps its columns to contact fields.
#[model]
pub struct ContactImport {
    pub id: i64,
    pub company_id: i64,
    pub contact_list_id: Option<i64>,
    pub tag_ids: Json<Vec<i64>>,
    #[default]
    pub subscribed: bool,
    #[serde(skip)]
    pub path: String,
    pub columns: Json<Vec<ImportColumn>>,
    pub mapping: Json<Vec<String>>,
    #[default]
    pub status: ImportStatus,
    #[default]
    pub processed: i64,
    #[default]
    pub skipped: i64,
    #[default]
    pub total: i64,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to]
    pub contact_list: BelongsTo<Option<ContactList>>,
}
