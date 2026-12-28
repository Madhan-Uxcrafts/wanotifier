use laravel::queue::{Queueable, job};

use crate::models::{Message, WhatsAppAccount};
use crate::services::whatsapp::{self, WhatsAppError};

/// Shows the contact blue ticks on this message and the ones before it.
#[derive(Queueable)]
pub struct MarkAsRead {
    pub message: Message,
}

#[job(name = "messages.mark-as-read", tries = 3, backoff = 30.seconds())]
impl MarkAsRead {
    async fn handle(self) -> laravel::Result<()> {
        let Some(wa_message_id) = &self.message.wa_message_id else {
            return Ok(());
        };
        let account = WhatsAppAccount::of(self.message.company_id).await?;

        match whatsapp::mark_as_read(&account, wa_message_id).await {
            // Meta refuses for good, such as for a message that is too old...
            Err(error) if error.is::<WhatsAppError>() => Ok(()),
            result => result,
        }
    }
}
