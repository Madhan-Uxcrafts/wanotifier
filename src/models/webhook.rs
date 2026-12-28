use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::Company;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
pub enum WebhookEvent {
    #[serde(rename = "message.received")]
    MessageReceived,
    #[serde(rename = "message.status")]
    MessageStatus,
    #[serde(rename = "contact.created")]
    ContactCreated,
    #[serde(rename = "contact.updated")]
    ContactUpdated,
}

impl WebhookEvent {
    pub fn name(self) -> &'static str {
        match self {
            WebhookEvent::MessageReceived => "message.received",
            WebhookEvent::MessageStatus => "message.status",
            WebhookEvent::ContactCreated => "contact.created",
            WebhookEvent::ContactUpdated => "contact.updated",
        }
    }
}

/// An address of the company's own that hears about its events.
#[model]
pub struct Webhook {
    pub id: i64,
    pub company_id: i64,
    pub url: String,
    pub events: Json<Vec<WebhookEvent>>,
    #[serde(skip)]
    pub secret: Option<Encrypted<String>>,
    #[default]
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[has_many]
    pub webhook_deliveries: HasMany<WebhookDelivery>,
}

#[factory(Webhook)]
pub struct WebhookFactory;

impl WebhookFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<Webhook> {
        create!(Webhook {
            company: Company::factory(),
            url: "https://hooks.example.com/whatsapp",
            events: vec![
                WebhookEvent::MessageReceived,
                WebhookEvent::MessageStatus,
                WebhookEvent::ContactCreated,
                WebhookEvent::ContactUpdated,
            ],
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStatus {
    Pending,
    Delivered,
    Failed,
}

/// One event on its way to a webhook. Every attempt sends the same payload and `delivery_id`.
#[model]
pub struct WebhookDelivery {
    pub id: i64,
    pub webhook_id: i64,
    pub delivery_id: String,
    pub event: WebhookEvent,
    pub payload: String,
    #[default]
    pub status: DeliveryStatus,
    #[default]
    pub attempts: i32,
    pub response_status: Option<i32>,
    pub error: Option<String>,
    pub last_attempt_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub webhook: BelongsTo<Webhook>,
}
