use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Company, Contact, User};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ConversationStatus {
    Open,
    Closed,
}

/// The shared-inbox thread with one contact. Its messages are the contact's messages.
#[model]
pub struct Conversation {
    pub id: i64,
    pub company_id: i64,
    pub contact_id: i64,
    pub assigned_user_id: Option<u64>,
    #[default]
    pub status: ConversationStatus,
    #[default]
    pub unread: bool,
    pub last_message_at: Timestamp,
    pub last_inbound_at: Option<Timestamp>,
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
}

impl Conversation {
    /// WhatsApp only allows free-form messages within 24 hours of the contact's last message; after that, only templates.
    pub fn can_send_text(&self) -> bool {
        self.last_inbound_at
            .is_some_and(|last| !last.plus(24.hours()).is_past())
    }

    /// Opens (or reopens) the contact's conversation and flags it unread for the team.
    pub async fn record_inbound(contact: &Contact) -> laravel::Result<Conversation> {
        let now = laravel::now();

        match Conversation::first_where(Conversation::contact_id.eq(contact.id)).await? {
            Some(mut conversation) => {
                update!(conversation {
                    status: ConversationStatus::Open,
                    unread: true,
                    last_message_at: now.clone(),
                    last_inbound_at: now,
                })
                .await?;

                Ok(conversation)
            }
            None => {
                create!(Conversation {
                    company_id: contact.company_id,
                    contact: contact,
                    unread: true,
                    last_message_at: now.clone(),
                    last_inbound_at: now,
                })
                .await
            }
        }
    }

    pub async fn record_outbound(&mut self) -> laravel::Result<()> {
        update!(self {
            unread: false,
            last_message_at: laravel::now(),
        })
        .await?;

        Ok(())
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
