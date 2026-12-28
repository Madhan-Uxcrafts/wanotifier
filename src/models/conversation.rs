use laravel::auth::{Access, policy};
use laravel::db::{self, Condition, col};
use laravel::model::{BelongsTo, Faker, FoundOrCreated, IntoCreate, create, factory, model, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{ChatAccess, Company, Contact, Team, User};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ConversationStatus {
    Open,
    Closed,
}

/// What a message from a contact means for their chat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arrival {
    /// It starts a chat that nobody handles yet.
    New,
    Reopened,
    Ongoing,
}

/// The shared-inbox thread with one contact. Its messages are the contact's messages.
#[model]
pub struct Conversation {
    pub id: i64,
    pub company_id: i64,
    pub contact_id: i64,
    pub assigned_user_id: Option<u64>,
    /// Change it, and the user, with `actions::assignments::assign`, which keeps the history.
    pub assigned_team_id: Option<i64>,
    #[default]
    pub status: ConversationStatus,
    #[default]
    pub unread: bool,
    pub last_message_at: Timestamp,
    pub last_inbound_at: Option<Timestamp>,
    /// When a member last opened or answered the chat while it was unread.
    pub read_at: Option<Timestamp>,
    /// Since when a contact who started or reopened the chat has been waiting for a first answer from a person.
    pub waiting_since: Option<Timestamp>,
    /// Since when no chatbot answers here, because a person on the team does.
    pub bots_paused_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub company: BelongsTo<Company>,
    #[belongs_to]
    pub contact: BelongsTo<Contact>,
    #[belongs_to]
    pub assigned_user: BelongsTo<Option<User>>,
    #[belongs_to]
    pub assigned_team: BelongsTo<Option<Team>>,
}

impl Conversation {
    /// WhatsApp only allows free-form messages within 24 hours of the contact's last message; after that, only templates.
    pub fn can_send_text(&self) -> bool {
        self.last_inbound_at
            .is_some_and(|last| !last.plus(24.hours()).is_past())
    }

    /// The chats that someone with this access may see. Filter every query for chats that a member sees with it.
    pub fn visible_with(access: ChatAccess, user_id: u64) -> Condition {
        let own = Conversation::assigned_user_id.eq(user_id);

        match access {
            ChatAccess::All => db::all([] as [Condition; 0]),
            ChatAccess::Teams => {
                let teams = db::table("team_user")
                    .select(["team_id"])
                    .filter(col("user_id").eq(user_id));

                own | Conversation::assigned_team_id.is_in(teams)
            }
            ChatAccess::Own => own,
        }
    }

    pub async fn visible_to(user: &User, company_id: i64) -> laravel::Result<Condition> {
        Ok(match user.chat_access_in(company_id).await? {
            Some(access) => Conversation::visible_with(access, user.id),
            None => db::any([] as [Condition; 0]),
        })
    }

    /// Opens (or reopens) the contact's conversation and flags it unread for the team. Call `inbox::receive` instead,
    /// which also gives the chat to someone.
    pub async fn record_inbound(contact: &Contact) -> laravel::Result<(Conversation, Arrival)> {
        let now = laravel::now().timestamp();
        let conversation = Conversation::first_or_create(
            Conversation::contact_id.eq(contact.id),
            create!(Conversation {
                company_id: contact.company_id,
                unread: true,
                last_message_at: now,
                last_inbound_at: now,
                waiting_since: now,
                ..
            }),
        )
        .found_or_created()
        .await?;
        let found = match conversation {
            FoundOrCreated::Created(conversation) => return Ok((conversation, Arrival::New)),
            FoundOrCreated::Found(conversation) => conversation,
        };

        db::transaction(async |_| {
            // Of two messages that arrive at once, only one reopens the chat...
            let mut conversation = found.lock().await?;
            let is_first = conversation.last_inbound_at.is_none();
            let arrival = match conversation.status {
                ConversationStatus::Closed => Arrival::Reopened,
                ConversationStatus::Open if is_first && !conversation.is_assigned() => Arrival::New,
                ConversationStatus::Open => Arrival::Ongoing,
            };
            let waiting_since = if is_first || arrival == Arrival::Reopened {
                Some(now)
            } else {
                conversation.waiting_since
            };

            update!(conversation {
                status: ConversationStatus::Open,
                unread: true,
                last_message_at: now,
                last_inbound_at: now,
                waiting_since: waiting_since,
            })
            .await?;

            Ok((conversation, arrival))
        })
        .await
    }

    pub async fn record_outbound(&mut self) -> laravel::Result<()> {
        update!(self {
            unread: false,
            last_message_at: laravel::now(),
            read_at: laravel::now(),
        })
        .await?;

        Ok(())
    }

    /// Records that a member answered, and how long the contact waited if it's the first answer.
    pub async fn record_reply(&mut self, user: &User) -> laravel::Result<()> {
        db::transaction(async |_| {
            let mut conversation = self.lock().await?;

            if let Some(since) = conversation.waiting_since {
                let waited = laravel::now().timestamp().as_second() - since.as_second();
                create!(FirstReply {
                    company_id: conversation.company_id,
                    conversation: &conversation,
                    user: user,
                    waited_seconds: waited.max(0),
                })
                .await?;
                update!(conversation {
                    waiting_since: None::<Timestamp>
                })
                .await?;
            }

            Ok(())
        })
        .await?;

        self.record_outbound().await
    }

    pub fn is_open(&self) -> bool {
        self.status == ConversationStatus::Open
    }

    pub fn is_assigned(&self) -> bool {
        self.assigned_user_id.is_some() || self.assigned_team_id.is_some()
    }

    /// Reads the conversation again and holds off other changes until the transaction ends.
    pub async fn lock(&self) -> laravel::Result<Conversation> {
        Conversation::query()
            .filter(Conversation::id.eq(self.id))
            .lock_for_update()
            .first_or_fail()
            .await
    }
}

/// How long a contact waited until a person answered. Automatic messages don't make one.
#[model(table = "first_replies")]
pub struct FirstReply {
    pub id: i64,
    pub company_id: i64,
    pub conversation_id: i64,
    pub user_id: u64,
    pub waited_seconds: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub conversation: BelongsTo<Conversation>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

pub struct ConversationPolicy;

#[policy]
impl ConversationPolicy {
    /// Whoever may see a chat may also answer it, close it and pass it on. For everyone else it doesn't exist.
    pub async fn view(user: &User, conversation: &Conversation) -> laravel::Result<Access> {
        let visible = Conversation::visible_to(user, conversation.company_id).await?;
        let is_visible = Conversation::query()
            .filter(Conversation::id.eq(conversation.id))
            .filter(visible)
            .exists()
            .await?;

        Ok(if is_visible {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        })
    }
}

#[factory(Conversation)]
pub struct ConversationFactory;

impl ConversationFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<Conversation> {
        create!(Conversation {
            company: Company::factory(),
            contact: Contact::factory(),
            last_message_at: laravel::now(),
            last_inbound_at: laravel::now(),
        })
    }

    pub fn expired(self) -> Self {
        self.state(|conversation, _| conversation.last_inbound_at(laravel::now().minus(25.hours())))
    }
}
