use laravel::db::Condition;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::Company;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MatchType {
    Exact,
    Contains,
}

/// A canned text answer sent automatically when an incoming message matches its keyword.
#[model]
pub struct AutoReply {
    pub id: i64,
    pub company_id: i64,
    pub keyword: String,
    pub match_type: MatchType,
    pub reply: String,
    #[default]
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
}

impl AutoReply {
    pub fn is_active() -> Condition {
        AutoReply::active.eq(true)
    }

    pub fn matches(&self, text: &str) -> bool {
        let text = text.trim().to_lowercase();
        let keyword = self.keyword.trim().to_lowercase();

        match self.match_type {
            MatchType::Exact => text == keyword,
            MatchType::Contains => text.contains(&keyword),
        }
    }
}

#[factory(AutoReply)]
pub struct AutoReplyFactory;

impl AutoReplyFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<AutoReply> {
        create!(AutoReply {
            company: Company::factory(),
            keyword: "hours",
            match_type: MatchType::Contains,
            reply: "We're open 9am to 6pm, Monday to Saturday.",
        })
    }

    pub fn inactive(self) -> Self {
        self.state(|reply, _| reply.active(false))
    }
}
