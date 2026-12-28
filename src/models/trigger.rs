use laravel::crypt::Encrypted;
use laravel::db::{self, Json};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::models::{Company, Contact, ContactList, Message, MessageTemplate};

/// Who a trigger writes to: the people each request names, or always the same contact or list.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TriggerAudience {
    Request,
    Contact,
    List,
}

/// Where a request keeps each detail, as paths such as `customer.phone` or `items.0.name`. The paths after
/// `recipients` start at each recipient, and an empty `recipients` means that the whole request is about one person.
#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize, db::Json)]
pub struct TriggerMapping {
    #[serde(default)]
    #[validate(max_length(200))]
    pub recipients: Option<String>,
    #[serde(default)]
    #[validate(max_length(200))]
    pub phone: Option<String>,
    #[serde(default)]
    #[validate(max_length(200))]
    pub name: Option<String>,
    #[serde(default)]
    #[validate(max_length(200))]
    pub lists: Option<String>,
    #[serde(default)]
    #[validate(max_length(200))]
    pub tags: Option<String>,
}

impl Default for TriggerMapping {
    fn default() -> Self {
        TriggerMapping {
            recipients: Some("recipients".into()),
            phone: Some("phone".into()),
            name: Some("name".into()),
            lists: Some("lists".into()),
            tags: Some("tags".into()),
        }
    }
}

/// Where to find one of the template's `{{n}}` values, looking in the recipient first and then in the whole request.
#[laravel::input]
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct TriggerVariable {
    #[serde(default)]
    #[validate(max_length(200))]
    pub path: Option<String>,
    #[serde(default)]
    #[validate(max_length(1024))]
    pub fallback: Option<String>,
}

/// Sends a template whenever another system posts to its secret URL.
#[model]
pub struct Trigger {
    pub id: i64,
    pub company_id: i64,
    pub title: String,
    pub message_template_id: Option<i64>,
    #[serde(skip)]
    pub token: Encrypted<String>,
    #[serde(skip)]
    pub token_hash: String,
    #[default]
    pub active: bool,
    #[default]
    pub delay_minutes: i32,
    #[default]
    pub audience: TriggerAudience,
    pub contact_id: Option<i64>,
    pub contact_list_id: Option<i64>,
    pub mapping: TriggerMapping,
    #[default]
    pub variables: Json<Vec<TriggerVariable>>,
    /// An example request, which the form offers to pick fields from.
    pub sample: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to]
    pub message_template: BelongsTo<Option<MessageTemplate>>,
    #[belongs_to]
    pub contact: BelongsTo<Option<Contact>>,
    #[belongs_to]
    pub contact_list: BelongsTo<Option<ContactList>>,
    #[has_many]
    pub trigger_requests: HasMany<TriggerRequest>,
}

impl Trigger {
    pub fn new_token() -> String {
        str::random(48)
    }

    pub fn hash(token: &str) -> String {
        hex::encode(Sha256::digest(token))
    }
}

#[factory(Trigger)]
pub struct TriggerFactory;

impl TriggerFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Trigger> {
        let token = Trigger::new_token();

        create!(Trigger {
            company: Company::factory(),
            title: fake.sentence(),
            message_template: MessageTemplate::factory().approved(),
            token_hash: Trigger::hash(&token),
            token,
            mapping: TriggerMapping::default(),
            variables: vec![TriggerVariable {
                path: Some("variables.0".into()),
                fallback: None,
            }],
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TriggerRequestStatus {
    /// At least one message was queued.
    Queued,
    /// The request was fine, but nobody in it could be written to.
    Skipped,
    /// Nothing was done, because of `error`.
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecipientResult {
    pub phone: String,
    /// Why nothing was sent, or `None` when the message was queued.
    pub skipped: Option<String>,
}

/// One call to a trigger's URL.
#[model]
pub struct TriggerRequest {
    pub id: i64,
    pub trigger_id: i64,
    pub idempotency_key: Option<String>,
    pub payload: String,
    pub status: TriggerRequestStatus,
    pub error: Option<String>,
    #[default]
    pub queued: i64,
    #[default]
    pub skipped: i64,
    #[default]
    pub results: Json<Vec<RecipientResult>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub trigger: BelongsTo<Trigger>,
    #[has_many]
    pub messages: HasMany<Message>,
}
