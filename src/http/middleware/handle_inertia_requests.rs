use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::config::services::WhatsApp;
use crate::models::{Conversation, ConversationStatus, User};

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        let whatsapp = laravel::config().section::<WhatsApp>().clone();
        let is_configured = [&whatsapp.access_token, &whatsapp.phone_number_id]
            .iter()
            .all(|value| value.as_deref().is_some_and(|value| !value.is_empty()));

        let unread_conversations = match &user {
            Some(_) => {
                Conversation::query()
                    .filter(Conversation::status.eq(ConversationStatus::Open))
                    .filter(Conversation::unread.eq(true))
                    .count()
                    .await?
            }
            None => 0,
        };

        Ok(props! {
            name => laravel::config().app.name.clone(),
            auth => json!({ "user": user }),
            whatsappConfigured => is_configured,
            unreadConversations => unread_conversations,
        })
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
