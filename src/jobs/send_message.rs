use laravel::cache;
use laravel::model::update;
use laravel::prelude::*;
use laravel::queue::{Attempt, Queueable, job};

use crate::actions::media;
use crate::models::{
    Company, Contact, Direction, Message, MessageContent, MessageStatus, MessageTemplate, WhatsAppAccount,
};
use crate::services::whatsapp;

const TRIES: u32 = 3;

/// Delivers one outbound message (a broadcast, an inbox reply, or an auto-reply) through the WhatsApp Cloud API.
#[derive(Queueable)]
pub struct SendMessage {
    pub message: Message,
}

#[job(name = "messages.send", tries = 3, backoff = [30.seconds(), 5.minutes()], timeout = 3.minutes())]
impl SendMessage {
    async fn handle(self, attempt: &Attempt) -> laravel::Result<()> {
        // An interrupted broadcast can queue the same message twice. This outlasts the job's timeout...
        let lock = cache::lock(&format!("messages.send.{}", self.message.id), 200.seconds())?;

        if lock.get(async || send(self.message, attempt).await).await?.is_none() {
            attempt.release(1.minutes());
        }

        Ok(())
    }
}

async fn send(mut message: Message, attempt: &Attempt) -> laravel::Result<()> {
    message.refresh().await?;
    // A worker that stops halfway can leave a message that was sent on the queue...
    if message.direction != Direction::Outbound || message.status != MessageStatus::Queued {
        return Ok(());
    }

    let contact = Contact::find_or_fail(message.contact_id).await?;
    if let Some(reason) = reason_to_skip(&message, &contact).await? {
        update!(message {
            status: MessageStatus::Failed,
            error: reason
        })
        .await?;

        return Ok(());
    }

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

/// Things that can change while a message waits in the queue.
async fn reason_to_skip(message: &Message, contact: &Contact) -> laravel::Result<Option<&'static str>> {
    if message.campaign_id.is_some() && !contact.subscribed {
        return Ok(Some("This contact opted out before the broadcast reached them."));
    }

    let company = Company::find_or_fail(message.company_id).await?;

    Ok(company.is_suspended().then_some("This company is suspended."))
}

async fn deliver(message: &Message, contact: &Contact) -> laravel::Result<String> {
    let account = WhatsAppAccount::of(message.company_id).await?;

    match message.message_template_id {
        Some(template_id) => {
            let template = MessageTemplate::find_or_fail(template_id).await?;
            let header = match message.template_header_media_id {
                Some(id) => Some(media::upload_to_whatsapp(&account, id).await?),
                None => None,
            };

            whatsapp::send_template(
                &account,
                &contact.phone,
                &template,
                header.as_ref(),
                &message.template_params,
                &message.template_button_params,
            )
            .await
        }
        None => {
            let content = message
                .content
                .clone()
                .unwrap_or_else(|| MessageContent::text(&message.body));
            let file = match content.media() {
                Some((id, _)) => Some(media::upload_to_whatsapp(&account, id).await?),
                None => None,
            };

            whatsapp::send_content(&account, &contact.phone, &content, file.as_ref()).await
        }
    }
}
