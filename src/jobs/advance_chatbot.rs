use laravel::queue::{Queueable, job};

use crate::actions::chatbots::engine;
use crate::models::ChatbotSession;

/// Carries out a chatbot's steps until it has to wait. Running it twice, or at the same time, does nothing twice.
#[derive(Queueable)]
pub struct AdvanceChatbot {
    pub chatbot_session: ChatbotSession,
}

#[job(name = "chatbots.advance", tries = 3, backoff = [5.seconds(), 30.seconds()], timeout = 5.minutes())]
impl AdvanceChatbot {
    async fn handle(self) -> laravel::Result<()> {
        engine::run(self.chatbot_session.id).await
    }

    async fn failed(self, _error: &laravel::Error) -> laravel::Result<()> {
        engine::give_up(self.chatbot_session.id).await
    }
}
