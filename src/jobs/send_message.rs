use laravel::cache;
use laravel::model::update;
use laravel::prelude::*;
use laravel::queue::{Attempt, Queueable, job};

use crate::actions::automations;
use crate::actions::campaign_results::{is_temporary, record_failure, record_progress};
use crate::actions::{media, sequences};
use crate::models::{
    AutoReplyRun, Company, Contact, Direction, Message, MessageContent, MessageStatus, MessageTemplate, WhatsAppAccount,
};
use crate::services::whatsapp::{self, WhatsAppError};

const TRIES: u32 = 3;

/// Delivers one outbound message (a broadcast, an inbox reply, or an automatic answer) through the WhatsApp Cloud API.
#[derive(Queueable)]
pub struct SendMessage {
    pub message: Message,
}

#[job(name = "messages.send", tries = 3, backoff = [30.seconds(), 5.minutes()], timeout = 3.minutes())]
impl SendMessage {
    async fn handle(self, attempt: &Attempt) -> laravel::Result<()> {
        // An interrupted broadcast can queue the same message twice. This outlasts the job's timeout...
        let lock = cache::lock(&format!("messages.send.{}", self.message.id), 200.seconds())?;

        if lock
            .get(async || Box::pin(send(self.message, attempt)).await)
            .await?
            .is_none()
        {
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
        return record_failure(&mut message, Some(reason.to_owned()), None).await;
    }

    match Box::pin(deliver(&message, &contact)).await {
        Ok(wa_message_id) => {
            update!(message {
                status: MessageStatus::Sent,
                wa_message_id: wa_message_id,
                error: None::<String>,
            })
            .await?;

            // Saved separately, so that nothing that goes wrong here makes it look unsent...
            record_progress(&mut message, MessageStatus::Sent).await
        }
        Err(error) => {
            let code = match error.downcast_ref::<WhatsAppError>() {
                Some(WhatsAppError::Rejected(_, code)) => *code,
                _ => None,
            };
            if attempt.number() < TRIES && code.is_none_or(is_temporary) {
                return Err(error);
            }

            record_failure(&mut message, Some(error.to_string()), code).await
        }
    }
}

/// Things that can change while a message waits in the queue.
async fn reason_to_skip(message: &Message, contact: &Contact) -> laravel::Result<Option<&'static str>> {
    if message.campaign_id.is_some() && !contact.subscribed {
        return Ok(Some("This contact opted out before the broadcast reached them."));
    }
    let mut values = message
        .template_params
        .iter()
        .chain(message.template_button_params.iter());
    if message.campaign_id.is_some() && values.any(|value| value.trim().is_empty()) {
        return Ok(Some(
            "This contact lacks a detail that the message needs, and the broadcast has nothing to say instead.",
        ));
    }

    if (message.trigger_request_id.is_some() || message.sequence_step_id.is_some()) && !contact.subscribed {
        return Ok(Some("This contact opted out before the message reached them."));
    }
    if message.sequence_step_id.is_some() && Box::pin(sequences::has_left(message)).await? {
        return Ok(Some("This contact left the sequence before the message reached them."));
    }

    if let Some(reason) = automations::reason_to_skip(message, contact).await? {
        return Ok(Some(reason));
    }

    if !contact.subscribed
        && AutoReplyRun::query()
            .filter(AutoReplyRun::message_id.eq(message.id))
            .exists()
            .await?
    {
        return Ok(Some("This contact opted out before the message reached them."));
    }

    let is_from_bot = message.chatbot_session_id.is_some() && message.message_template_id.is_some();
    if is_from_bot && !contact.subscribed {
        return Ok(Some("This contact opted out before the message reached them."));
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
