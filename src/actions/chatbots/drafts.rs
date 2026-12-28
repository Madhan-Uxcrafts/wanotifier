use laravel::db;
use laravel::model::{create, update};

use super::checks::{Issue, issues};
use super::live_version;
use crate::models::{Chatbot, ChatbotVersion, Flow, User};

pub enum Saved {
    /// The draft's new revision.
    Yes(i64),
    /// Someone else saved the draft since `revision`.
    Outdated,
}

/// Saves the draft if it's still the one with this revision. It only goes live with `publish`.
pub async fn save_draft(chatbot: &Chatbot, revision: i64, flow: &Flow) -> laravel::Result<Saved> {
    db::transaction(async |_| {
        let mut chatbot = locked(chatbot.id).await?;
        if chatbot.draft_revision != revision {
            return Ok(Saved::Outdated);
        }

        let next = revision + 1;
        update!(chatbot {
            draft: flow.clone(),
            draft_revision: next
        })
        .await?;

        Ok(Saved::Yes(next))
    })
    .await
}

/// Makes the draft the version that new conversations follow, or returns what's wrong with it.
pub async fn publish(chatbot: &Chatbot, user: &User) -> laravel::Result<Vec<Issue>> {
    db::transaction(async |_| {
        let mut chatbot = locked(chatbot.id).await?;
        let flow: Flow = (*chatbot.draft).clone();
        let issues = Box::pin(issues(&chatbot, &flow)).await?;
        if !issues.is_empty() {
            return Ok(issues);
        }

        let number = live_version(chatbot.id).await?.map_or(0, |version| version.number) + 1;
        let trigger = flow.trigger.clone();
        create!(ChatbotVersion {
            chatbot_id: chatbot.id,
            user_id: user.id,
            number,
            flow,
        })
        .await?;
        update!(chatbot {
            live_trigger: trigger,
            published_at: laravel::now(),
        })
        .await?;

        Ok(Vec::new())
    })
    .await
}

async fn locked(chatbot_id: i64) -> laravel::Result<Chatbot> {
    Chatbot::query()
        .filter(Chatbot::id.eq(chatbot_id))
        .lock_for_update()
        .first_or_fail()
        .await
}
