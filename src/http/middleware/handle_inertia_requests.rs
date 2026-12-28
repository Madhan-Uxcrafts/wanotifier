use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Company, CompanyStatus, Conversation, ConversationStatus, Role, User};

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;

        let companies = match &user {
            Some(user) => {
                user.companies()
                    .joined()
                    .query(|companies| {
                        companies
                            .filter(Company::status.eq(CompanyStatus::Active))
                            .order_by(Company::name)
                    })
                    .get()
                    .await?
            }
            None => Vec::new(),
        };
        let current = companies
            .iter()
            .find(|company| request.route("company") == Some(company.slug.as_str()));

        let unread_conversations = match (current, &user) {
            (Some(company), Some(user)) => {
                company
                    .conversations()
                    .filter(Conversation::status.eq(ConversationStatus::Open))
                    .filter(Conversation::unread.eq(true))
                    .filter(Conversation::visible_with(company.join.visible_chats(), user.id))
                    .count()
                    .await?
            }
            _ => 0,
        };

        let whatsapp_connected = match current {
            Some(company) => company.whatsapp_account().exists().await?,
            None => false,
        };

        Ok(props! {
            name => laravel::config().app.name.clone(),
            auth => json!({
                "user": user,
                "is_super_admin": user.as_ref().is_some_and(|user| user.is_super_admin),
            }),
            company => current.map(|company| json!({
                "name": company.name,
                "slug": company.slug,
                "can_manage": company.join.role.can_manage(),
                "is_owner": company.join.role == Role::Owner,
            })),
            companies => companies
                .iter()
                .map(|company| json!({ "name": company.name, "slug": company.slug }))
                .collect::<Vec<_>>(),
            whatsappConnected => whatsapp_connected,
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
