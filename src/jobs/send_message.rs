use laravel::model::update;
use laravel::queue::{Attempt, Queueable, job};

use crate::models::{Contact, Direction, Message, MessageStatus, MessageTemplate, WhatsAppAccount};
use crate::services::whatsapp;

const TRIES: u32 = 3;

/// Delivers one outbound message (a broadcast, an inbox reply, or an auto-reply) through the WhatsApp Cloud API.
#[derive(Queueable)]
pub struct SendMessage {
    pub message: Message,
}

#[job(name = "messages.send", tries = 3, backoff = [30.seconds(), 5.minutes()])]
impl SendMessage {
    async fn handle(self, attempt: &Attempt) -> laravel::Result<()> {
        let mut message = self.message;
        // A worker that stops halfway can leave a message that was sent on the queue...
        if message.direction != Direction::Outbound || message.status != MessageStatus::Queued {
            return Ok(());
        }

        let contact = Contact::find_or_fail(message.contact_id).await?;

        match deliver(&message, &contact).await {
            Ok(wa_message_id) => {
                update!(message {
                    status: MessageStatus::Sent,
                    wa_message_id: wa_message_id,
                    error: None::<String>,
                })
                .await?;
            }
            Err(error) if attempt.number() < TRIES => return Err(error),
            Err(error) => {
                update!(message {
                    status: MessageStatus::Failed,
                    error: error.to_string()
                })
                .await?;
            }
        }

        Ok(())
    }
}

async fn deliver(message: &Message, contact: &Contact) -> laravel::Result<String> {
    let account = WhatsAppAccount::of(message.company_id).await?;

    match message.message_template_id {
        Some(template_id) => {
            let template = MessageTemplate::find_or_fail(template_id).await?;
            whatsapp::send_template(&account, &contact.phone, &template, &message.template_params).await
        }
        None => whatsapp::send_text(&account, &contact.phone, &message.body).await,
    }
}
