use laravel::db::Json;
use laravel::model::{BelongsTo, Changes, Draft, Hooks, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{
    Campaign, ChatbotSession, Company, Contact, MessageContent, MessageTemplate, ReceivedContent, SequenceStep,
    TriggerRequest, User,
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

/// What made us send a message. Reports show their sources in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MessageSource {
    Broadcast,
    Triggered,
    Inbox,
    AutoReply,
    Automation,
    Chatbot,
    Sequence,
    Api,
}

impl MessageSource {
    pub const ALL: [MessageSource; 8] = [
        MessageSource::Broadcast,
        MessageSource::Triggered,
        MessageSource::Inbox,
        MessageSource::AutoReply,
        MessageSource::Automation,
        MessageSource::Chatbot,
        MessageSource::Sequence,
        MessageSource::Api,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            MessageSource::Broadcast => "Broadcasts",
            MessageSource::Triggered => "Triggered messages",
            MessageSource::Inbox => "Inbox",
            MessageSource::AutoReply => "Auto-replies",
            MessageSource::Automation => "Automations",
            MessageSource::Chatbot => "Chatbots",
            MessageSource::Sequence => "Sequences",
            MessageSource::Api => "API",
        }
    }

    /// The source of a message that wasn't saved with one.
    fn guess(campaign_id: Option<i64>, trigger_request_id: Option<i64>, user_id: Option<u64>) -> MessageSource {
        if campaign_id.is_some() {
            MessageSource::Broadcast
        } else if trigger_request_id.is_some() {
            MessageSource::Triggered
        } else if user_id.is_some() {
            MessageSource::Inbox
        } else {
            MessageSource::AutoReply
        }
    }
}

/// An earlier attempt at a message that was tried again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PastFailure {
    pub failed_at: Timestamp,
    pub error: Option<String>,
}

/// One WhatsApp message. Outbound messages with a template are sent as that template, the rest as their
/// content, or as plain text when they have none.
#[model(hooks)]
pub struct Message {
    pub id: i64,
    pub company_id: i64,
    pub contact_id: i64,
    pub campaign_id: Option<i64>,
    pub message_template_id: Option<i64>,
    pub trigger_request_id: Option<i64>,
    pub sequence_step_id: Option<i64>,
    /// The chatbot conversation it was sent in, if a chatbot sent it.
    pub chatbot_session_id: Option<i64>,
    #[default]
    pub template_params: Json<Vec<String>>,
    pub template_header_media_id: Option<i64>,
    #[default]
    pub template_button_params: Json<Vec<String>>,
    pub user_id: Option<u64>,
    pub direction: Direction,
    /// Filled in when it leaves the queue, if whatever sends it didn't say.
    pub source: Option<MessageSource>,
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
    /// The moment reports count it under: when it was sent, received, or failed without being sent.
    pub reported_at: Option<Timestamp>,
    pub sent_at: Option<Timestamp>,
    /// Stays empty when Meta only reports that the message was read.
    pub delivered_at: Option<Timestamp>,
    pub read_at: Option<Timestamp>,
    /// The country code of the contact's number, which decides Meta's price.
    #[serde(skip)]
    pub calling_code: Option<String>,
    /// Whether Meta charges for it, once Meta has said so.
    #[serde(skip)]
    pub billable: Option<bool>,
    #[serde(skip)]
    pub pricing_category: Option<String>,
    #[serde(skip)]
    pub pricing_type: Option<String>,
    #[serde(skip)]
    pub pricing_model: Option<String>,
    /// For a template message, how soon the contact wrote back.
    pub replied_after_seconds: Option<i64>,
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
    pub sequence_step: BelongsTo<Option<SequenceStep>>,
    #[belongs_to]
    pub chatbot_session: BelongsTo<Option<ChatbotSession>>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}

/// Keeps what reports need in step with the status, wherever that changes.
impl Hooks for Message {
    async fn creating(message: &mut Draft<Self>) -> laravel::Result<()> {
        let status = message.get(Message::status).copied();
        if status.is_none_or(|status| status == MessageStatus::Queued) {
            return Ok(());
        }

        let now = laravel::now().timestamp();
        if message.get(Message::reported_at).is_none() {
            message.set(Message::reported_at, Some(now));
        }
        if message.get(Message::direction) == Some(&Direction::Outbound) && message.get(Message::source).is_none() {
            let source = MessageSource::guess(
                message.get(Message::campaign_id).copied().flatten(),
                message.get(Message::trigger_request_id).copied().flatten(),
                message.get(Message::user_id).copied().flatten(),
            );
            message.set(Message::source, Some(source));
        }

        Ok(())
    }

    async fn updating(&mut self, changes: &Changes<Self>) -> laravel::Result<()> {
        if !changes.has(Message::status) {
            return Ok(());
        }

        if self.status == MessageStatus::Queued {
            self.forget_attempt();
            return Ok(());
        }

        let now = laravel::now().timestamp();
        if self.status != MessageStatus::Failed {
            self.sent_at.get_or_insert(now);
        }
        self.reported_at.get_or_insert(self.sent_at.unwrap_or(now));
        self.source.get_or_insert(MessageSource::guess(
            self.campaign_id,
            self.trigger_request_id,
            self.user_id,
        ));

        Ok(())
    }
}

impl Message {
    /// Clears what happened to the attempt before a retry, which counts on the day it goes out itself.
    fn forget_attempt(&mut self) {
        self.reported_at = None;
        self.sent_at = None;
        self.delivered_at = None;
        self.read_at = None;
        self.billable = None;
        self.pricing_category = None;
        self.pricing_type = None;
        self.pricing_model = None;
    }
}
