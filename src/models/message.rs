use laravel::db::Json;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{
    Campaign, ChatbotSession, Company, Contact, MessageContent, MessageTemplate, ReceivedContent, TriggerRequest, User,
};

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

/// An earlier attempt at a message that was tried again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PastFailure {
    pub failed_at: Timestamp,
    pub error: Option<String>,
}

/// One WhatsApp message. Outbound messages with a template are sent as that template, the rest as their
/// content, or as plain text when they have none.
#[model]
pub struct Message {
    pub id: i64,
    pub company_id: i64,
    pub contact_id: i64,
    pub campaign_id: Option<i64>,
    pub message_template_id: Option<i64>,
    pub trigger_request_id: Option<i64>,
    /// The chatbot conversation it was sent in, if a chatbot sent it.
    pub chatbot_session_id: Option<i64>,
    #[default]
    pub template_params: Json<Vec<String>>,
    pub template_header_media_id: Option<i64>,
    #[default]
    pub template_button_params: Json<Vec<String>>,
    pub user_id: Option<u64>,
    pub direction: Direction,
    /// The text, or a readable version of the content.
    pub body: String,
    pub content: Option<MessageContent>,
    pub received: Option<ReceivedContent>,
    pub status: MessageStatus,
    pub wa_message_id: Option<String>,
    pub error: Option<String>,
    /// Meta's code for the error, when it was Meta that refused the message.
    pub error_code: Option<i64>,
    /// How many times a broadcast has tried to reach this contact, counting the first.
    #[default]
    pub attempts: i32,
    /// When a failed broadcast message will be tried again.
    pub retry_at: Option<Timestamp>,
    #[default]
    pub past_failures: Json<Vec<PastFailure>>,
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
    pub chatbot_session: BelongsTo<Option<ChatbotSession>>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}
