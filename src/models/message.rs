use laravel::db::Json;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Campaign, Company, Contact, MessageTemplate, TriggerRequest, User};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Outbound,
    Inbound,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus {
    Queued,
    Sent,
    Delivered,
    Read,
    Failed,
    Received,
}

/// One WhatsApp message. Outbound messages with a template are sent as that template, the rest as plain text.
#[model]
pub struct Message {
    pub id: i64,
    pub company_id: i64,
    pub contact_id: i64,
    pub campaign_id: Option<i64>,
    pub message_template_id: Option<i64>,
    pub trigger_request_id: Option<i64>,
    #[default]
    pub template_params: Json<Vec<String>>,
    pub user_id: Option<u64>,
    pub direction: Direction,
    pub body: String,
    pub status: MessageStatus,
    pub wa_message_id: Option<String>,
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to]
    pub contact: BelongsTo<Contact>,
    #[belongs_to]
    pub campaign: BelongsTo<Option<Campaign>>,
    #[belongs_to]
    pub message_template: BelongsTo<Option<MessageTemplate>>,
    #[belongs_to]
    pub trigger_request: BelongsTo<Option<TriggerRequest>>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}
