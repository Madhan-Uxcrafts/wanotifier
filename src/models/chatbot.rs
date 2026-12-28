use laravel::crypt::Encrypted;
use laravel::db;
use laravel::model::{BelongsTo, Faker, HasMany, HasOne, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Company, Contact, Flow, FlowTrigger, User};

/// A conversation that runs by itself. Managers edit its draft, and contacts meet the version published last.
#[model]
pub struct Chatbot {
    pub id: i64,
    pub company_id: i64,
    pub name: String,
    #[default]
    pub active: bool,
    /// Encrypted, because steps that call other systems may hold their passwords.
    #[serde(skip)]
    pub draft: Encrypted<Flow>,
    /// Goes up with every saved change, so that two people editing at once can't undo each other's work.
    #[default]
    pub draft_revision: i64,
    /// What starts the published version, or `None` while nothing is published.
    pub live_trigger: Option<FlowTrigger>,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[has_many]
    pub chatbot_versions: HasMany<ChatbotVersion>,
    #[has_one(latest_of_many)]
    pub live_version: HasOne<Option<ChatbotVersion>>,
    #[has_many]
    pub chatbot_sessions: HasMany<ChatbotSession>,
}

/// What was published at one time. It never changes, so a contact finishes on the version they started.
#[model]
pub struct ChatbotVersion {
    pub id: i64,
    pub chatbot_id: i64,
    pub user_id: Option<u64>,
    pub number: i32,
    #[serde(skip)]
    pub flow: Encrypted<Flow>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub chatbot: BelongsTo<Chatbot>,
    #[belongs_to]
    pub user: BelongsTo<Option<User>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    /// Its steps are being carried out.
    Running,
    /// A question was asked.
    Waiting,
    /// A pause between two steps.
    Sleeping,
    /// Another system was called and hasn't answered yet.
    Calling,
    /// A team member took over, and may let the bot continue.
    Paused,
    Finished,
    /// The bot itself passed the conversation to the team.
    HandedOver,
    /// A team member took over and the conversation was closed.
    TakenOver,
    TimedOut,
    Stopped,
    Failed,
}

impl SessionStatus {
    /// The bot goes on from these by itself or when the contact writes.
    pub const GOING: [SessionStatus; 4] = [
        SessionStatus::Running,
        SessionStatus::Waiting,
        SessionStatus::Sleeping,
        SessionStatus::Calling,
    ];
}

/// What the contact wrote or chose in answer to a question.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, db::Json)]
pub struct Answer {
    pub text: Option<String>,
    /// The ID of the button or option, when it belongs to the question that was asked.
    pub choice: Option<String>,
}

/// One contact's way through a chatbot. A contact has at most one that hasn't ended.
#[model]
pub struct ChatbotSession {
    pub id: i64,
    pub company_id: i64,
    pub chatbot_id: i64,
    pub chatbot_version_id: i64,
    pub contact_id: i64,
    #[serde(skip)]
    pub active_contact_id: Option<i64>,
    pub status: SessionStatus,
    /// What it was doing when a team member took over.
    #[serde(skip)]
    pub paused_status: Option<SessionStatus>,
    /// The key of the step it is at.
    pub step: Option<String>,
    /// An answer that the current question hasn't looked at yet.
    #[serde(skip)]
    pub input: Option<Answer>,
    pub last_answer: Option<String>,
    /// How many answers to the current question weren't valid.
    #[default]
    pub tries: i32,
    /// Steps since the contact last wrote.
    #[default]
    pub steps_taken: i32,
    /// False once the bot goes on without the contact having written, such as after a pause.
    #[default]
    pub prompted: bool,
    #[serde(skip)]
    pub call_id: Option<String>,
    /// When the scheduler has to look at it: a pause ends, a question expires, or a worker must have stopped halfway.
    pub wake_at: Option<Timestamp>,
    #[serde(skip)]
    pub queued_at: Option<Timestamp>,
    pub error: Option<String>,
    pub ended_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to]
    pub chatbot: BelongsTo<Chatbot>,
    #[belongs_to]
    pub chatbot_version: BelongsTo<ChatbotVersion>,
    #[belongs_to]
    pub contact: BelongsTo<Contact>,
    #[has_many]
    pub chatbot_visits: HasMany<ChatbotVisit>,
}

/// One step that a session carried out.
#[model]
pub struct ChatbotVisit {
    pub id: i64,
    pub chatbot_id: i64,
    pub chatbot_session_id: i64,
    pub step: String,
    pub kind: String,
    /// The path it left by, or `None` while it's still there or where it ended.
    pub outcome: Option<String>,
    pub detail: Option<String>,
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub chatbot: BelongsTo<Chatbot>,
    #[belongs_to]
    pub chatbot_session: BelongsTo<ChatbotSession>,
}

#[factory(Chatbot)]
pub struct ChatbotFactory;

impl ChatbotFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Chatbot> {
        create!(Chatbot {
            company: Company::factory(),
            name: fake.unique().word(),
            draft: Flow::default(),
        })
    }
}
