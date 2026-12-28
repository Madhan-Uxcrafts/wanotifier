use laravel::db::{Condition, Json};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Company, Contact, MessageContent, MessageTemplate, TemplateValues};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MatchType {
    Exact,
    Contains,
}

/// An answer sent automatically when an incoming message matches one of its keywords: either any message content or an
/// approved template.
#[model]
pub struct AutoReply {
    pub id: i64,
    pub company_id: i64,
    pub keywords: Json<Vec<String>>,
    pub match_type: MatchType,
    pub content: Option<MessageContent>,
    pub message_template_id: Option<i64>,
    pub template_values: Option<TemplateValues>,
    #[default]
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to]
    pub message_template: BelongsTo<Option<MessageTemplate>>,
    #[has_many]
    pub runs: HasMany<AutoReplyRun>,
}

impl AutoReply {
    pub fn is_active() -> Condition {
        AutoReply::active.eq(true)
    }

    pub fn matches(&self, text: &str) -> bool {
        let text = text.trim().to_lowercase();

        self.keywords
            .iter()
            .map(|keyword| keyword.trim().to_lowercase())
            .filter(|keyword| !keyword.is_empty())
            .any(|keyword| match self.match_type {
                MatchType::Exact => text == keyword,
                MatchType::Contains => text.contains(&keyword),
            })
    }
}

/// One time an auto-reply answered a contact, or could not.
#[model]
pub struct AutoReplyRun {
    pub id: i64,
    pub company_id: i64,
    pub auto_reply_id: i64,
    pub contact_id: i64,
    /// The answer that was sent.
    pub message_id: Option<i64>,
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub auto_reply: BelongsTo<AutoReply>,
    #[belongs_to]
    pub contact: BelongsTo<Contact>,
}

#[factory(AutoReply)]
pub struct AutoReplyFactory;

impl AutoReplyFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<AutoReply> {
        create!(AutoReply {
            company: Company::factory(),
            keywords: Json(vec!["hours".to_owned()]),
            match_type: MatchType::Contains,
            content: MessageContent::text("We're open 9am to 6pm, Monday to Saturday."),
        })
    }

    pub fn inactive(self) -> Self {
        self.state(|reply, _| reply.active(false))
    }
}
