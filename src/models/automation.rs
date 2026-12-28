use laravel::db::Json;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Company, Contact, Message, MessageContent, OfficeHours};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AutomationKind {
    Greeting,
    OutOfOffice,
    SlowReply,
    OptOut,
    OptIn,
}

impl AutomationKind {
    pub const ALL: [AutomationKind; 5] = [
        AutomationKind::Greeting,
        AutomationKind::OutOfOffice,
        AutomationKind::SlowReply,
        AutomationKind::OptOut,
        AutomationKind::OptIn,
    ];

    pub fn has_keywords(self) -> bool {
        matches!(self, AutomationKind::OptOut | AutomationKind::OptIn)
    }

    fn default_keywords(self) -> &'static [&'static str] {
        match self {
            AutomationKind::OptOut => &["STOP", "UNSUBSCRIBE", "STOP ALL"],
            AutomationKind::OptIn => &["START"],
            _ => &[],
        }
    }
}

/// One of the basic automations. Each company has one of every kind, made the first time it's needed.
#[model]
pub struct Automation {
    pub id: i64,
    pub company_id: i64,
    pub kind: AutomationKind,
    /// When it was switched on. The words that unsubscribe or re-subscribe always work, so there this is only about
    /// the confirmation.
    pub active_since: Option<Timestamp>,
    pub content: Option<MessageContent>,
    /// The words that unsubscribe or re-subscribe someone.
    #[default]
    pub keywords: Json<Vec<String>>,
    /// Greet people again after this many days without a message from them.
    pub quiet_days: Option<i32>,
    /// How long someone waits for the team before the slow reply is sent.
    pub wait_minutes: Option<i32>,
    /// Whether the slow reply is only sent while the company is open.
    #[default]
    pub during_office_hours: bool,
    /// Kept with the out-of-office message. Read them with `OfficeHours::of`.
    pub office_hours: Option<OfficeHours>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[has_many]
    pub runs: HasMany<AutomationRun>,
}

impl Automation {
    pub async fn of(company_id: i64, kind: AutomationKind) -> laravel::Result<Automation> {
        let keywords: Vec<String> = kind.default_keywords().iter().map(|word| (*word).to_owned()).collect();

        Automation::first_or_create(
            Automation::company_id.eq(company_id) & Automation::kind.eq(kind),
            create!(Automation {
                keywords: Json(keywords),
                wait_minutes: (kind == AutomationKind::SlowReply).then_some(30),
                office_hours: (kind == AutomationKind::OutOfOffice).then(OfficeHours::default),
                ..
            }),
        )
        .await
    }

    /// The message to send, or `None` while it's switched off.
    pub fn active_content(&self) -> Option<&MessageContent> {
        self.active_since.and(self.content.as_ref())
    }

    /// Whether the text is one of the words and nothing else, whatever its case and spacing.
    pub fn is_keyword(&self, text: &str) -> bool {
        let text = Automation::comparable(text);

        self.keywords
            .iter()
            .any(|keyword| Automation::comparable(keyword) == text)
    }

    pub fn comparable(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
    }
}

/// One time an automation did its work for a contact.
#[model]
pub struct AutomationRun {
    pub id: i64,
    pub company_id: i64,
    pub automation_id: i64,
    pub contact_id: i64,
    /// What the contact wrote. An automation runs at most once for each message.
    pub incoming_message_id: i64,
    /// What was sent, or `None` when someone unsubscribed or re-subscribed without a confirmation.
    pub message_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub automation: BelongsTo<Automation>,
    #[belongs_to]
    pub contact: BelongsTo<Contact>,
    #[belongs_to]
    pub message: BelongsTo<Option<Message>>,
}
