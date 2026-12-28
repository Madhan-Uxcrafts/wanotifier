use std::pin::Pin;

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str;
use laravel::time::Span;
use serde::Serialize;
use serde_json::json;

use crate::actions::sequences;
use crate::http::resources::{ContactResource, MessageResource};
use crate::jobs::DeliverWebhook;
use crate::models::{Company, Contact, DeliveryStatus, Message, Webhook, WebhookDelivery, WebhookEvent};
use crate::services::webhooks::{self, Delivery};

/// Workers take these jobs last, so an address that doesn't answer never holds up a message.
pub const WEBHOOKS: &str = "webhooks";

pub async fn message_received(message: &Message) -> laravel::Result<()> {
    announce_message(message, WebhookEvent::MessageReceived).await
}

pub async fn message_status(message: &Message) -> laravel::Result<()> {
    announce_message(message, WebhookEvent::MessageStatus).await
}

/// Announces a new contact, and lets it join sequences. Call it once the contact has its lists, tags and attributes.
/// Imports use `sequences::import` instead, which announces nothing.
pub async fn contact_created(contact: &Contact) -> laravel::Result<()> {
    let webhooks = listening(contact.company_id, WebhookEvent::ContactCreated).await?;
    let sequences = Box::pin(sequences::affected(contact.company_id)).await?;
    if webhooks.is_empty() && sequences.is_empty() {
        return Ok(());
    }

    let contact = ContactResource::find(contact.id).await?;

    queue(&webhooks, WebhookEvent::ContactCreated, &json!({ "contact": contact })).await?;
    Box::pin(sequences::react(&sequences, &[], &[contact])).await
}

/// Runs `change`, announces each of the contacts it made a difference to, and lets them join and leave sequences.
/// It is boxed as its callers are already deep inside other futures, which together would overflow the stack.
pub fn contact_changes<'a, T: Send + 'a>(
    company_id: i64,
    ids: &'a [i64],
    change: impl Future<Output = laravel::Result<T>> + Send + 'a,
) -> Pin<Box<dyn Future<Output = laravel::Result<T>> + Send + 'a>> {
    let change = Box::pin(change);

    Box::pin(async move {
        let webhooks = listening(company_id, WebhookEvent::ContactUpdated).await?;
        let sequences = sequences::affected(company_id).await?;
        if webhooks.is_empty() && sequences.is_empty() {
            return change.await;
        }

        db::transaction(async |_| {
            let mut before = ContactResource::find_many(ids).await?;
            before.sort_unstable_by_key(|contact| contact.id);
            let result = change.await?;
            let after = ContactResource::find_many(ids).await?;

            for contact in &after {
                let changed = before
                    .binary_search_by_key(&contact.id, |before| before.id)
                    .is_ok_and(|index| contact.differs_from(&before[index]));
                if changed {
                    queue(&webhooks, WebhookEvent::ContactUpdated, &json!({ "contact": contact })).await?;
                }
            }
            Box::pin(sequences::react(&sequences, &before, &after)).await?;

            Ok(result)
        })
        .await
    })
}

/// Makes one attempt, and returns how long to wait before the next one if there should be one.
pub async fn attempt(mut delivery: WebhookDelivery, number: u32) -> laravel::Result<Option<Span>> {
    let webhook = Webhook::find_or_fail(delivery.webhook_id).await?;
    if delivery.status != DeliveryStatus::Pending {
        return Ok(None);
    }
    if !webhook.active {
        fail(&mut delivery, "The webhook was switched off.").await?;
        return Ok(None);
    }

    let result = webhooks::send(Delivery {
        url: &webhook.url,
        id: &delivery.delivery_id,
        event: delivery.event.name(),
        payload: &delivery.payload,
        secret: webhook.secret.as_ref().map(|secret| secret.as_str()),
    })
    .await;

    let (response_status, error, may_retry) = match result {
        Ok(status @ 200..=299) => (Some(status), None, false),
        Ok(status) => (
            Some(status),
            Some(format!("The address answered with status {status}.")),
            matches!(status, 408 | 429 | 500..=599),
        ),
        Err(error) if webhooks::is_blocked(&error) => (None, Some(webhooks::BlockedAddress.to_string()), false),
        Err(_) => (None, Some("The address didn't answer.".to_owned()), true),
    };

    let delay = may_retry.then(|| retry_after(number)).flatten();
    let status = match (&error, &delay) {
        (None, _) => DeliveryStatus::Delivered,
        (Some(_), Some(_)) => DeliveryStatus::Pending,
        (Some(_), None) => DeliveryStatus::Failed,
    };
    update!(delivery {
        status,
        attempts += 1,
        response_status: response_status.map(i32::from),
        error,
        last_attempt_at: laravel::now(),
    })
    .await?;

    Ok(delay)
}

pub async fn fail(delivery: &mut WebhookDelivery, reason: &str) -> laravel::Result<()> {
    update!(delivery {
        status: DeliveryStatus::Failed,
        error: reason,
    })
    .await?;

    Ok(())
}

/// Sends a failed delivery again with the same ID. Returns `false` when it didn't fail, or someone else was faster.
pub async fn retry(delivery: WebhookDelivery) -> laravel::Result<bool> {
    let failed = WebhookDelivery::query()
        .filter(WebhookDelivery::id.eq(delivery.id))
        .filter(WebhookDelivery::status.eq(DeliveryStatus::Failed));
    if update!(failed {
        status: DeliveryStatus::Pending
    })
    .await?
        == 0
    {
        return Ok(false);
    }

    let delivery = WebhookDelivery::find_or_fail(delivery.id).await?;
    DeliverWebhook { delivery }.dispatch().on_queue(WEBHOOKS).await?;

    Ok(true)
}

fn retry_after(attempt: u32) -> Option<Span> {
    match attempt {
        1 => Some(1.minutes()),
        2 => Some(5.minutes()),
        3 => Some(15.minutes()),
        _ => None,
    }
}

async fn announce_message(message: &Message, event: WebhookEvent) -> laravel::Result<()> {
    let webhooks = listening(message.company_id, event).await?;
    if webhooks.is_empty() {
        return Ok(());
    }

    let contact = ContactResource::find(message.contact_id).await?;

    queue(
        &webhooks,
        event,
        &json!({ "message": MessageResource::from(message), "contact": contact }),
    )
    .await
}

async fn listening(company_id: i64, event: WebhookEvent) -> laravel::Result<Vec<Webhook>> {
    let mut webhooks = Webhook::query()
        .filter(Webhook::company_id.eq(company_id))
        .filter(Webhook::active.eq(true))
        .order_by(Webhook::id)
        .get()
        .await?;
    webhooks.retain(|webhook| webhook.events.contains(&event));

    if !webhooks.is_empty() && Company::find_or_fail(company_id).await?.is_suspended() {
        webhooks.clear();
    }

    Ok(webhooks)
}

async fn queue(webhooks: &[Webhook], event: WebhookEvent, data: &impl Serialize) -> laravel::Result<()> {
    for webhook in webhooks {
        let delivery_id = str::uuid7().to_string();
        let payload = json!({
            "id": delivery_id,
            "event": event,
            "created_at": laravel::now().timestamp(),
            "data": data,
        });

        let delivery = create!(WebhookDelivery {
            webhook: webhook,
            delivery_id,
            event,
            payload: payload.to_string(),
        })
        .await?;

        DeliverWebhook { delivery }.dispatch().on_queue(WEBHOOKS).await?;
    }

    Ok(())
}
