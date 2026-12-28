use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::actions::outgoing_webhooks;
use crate::models::{Campaign, Contact, Message, MessageStatus};

/// Meta's codes for problems that pass by themselves, such as an outage, a rate limit, or someone getting too many
/// marketing messages today. Any other code would only fail again.
const TEMPORARY: [i64; 13] = [
    1, 2, 4, 80_007, 130_429, 131_000, 131_016, 131_048, 131_049, 131_056, 131_057, 133_004, 133_005,
];

/// Meta's codes for people who can't get the message or don't want it, rather than a problem with the template,
/// the payment or the sender.
const UNREACHABLE: [i64; 2] = [131_026, 131_050];

pub fn is_temporary(code: i64) -> bool {
    TEMPORARY.contains(&code)
}

/// Saves that the message was sent, delivered or read, and tags the contact when its broadcast asks for it.
pub async fn record_progress(message: &mut Message, status: MessageStatus) -> laravel::Result<()> {
    db::transaction(async |_| {
        update!(message {
            status: status,
            error: None::<String>,
            error_code: None::<i64>,
        })
        .await?;

        if let Some(campaign) = campaign_of(message).await? {
            // Kept off the stack, which is nearly used up this deep inside a webhook...
            Box::pin(outgoing_webhooks::contact_changes(
                message.company_id,
                &[message.contact_id],
                tag_contact(&campaign, message),
            ))
            .await?;
        }

        Ok(())
    })
    .await
}

/// Saves that the message failed, and plans the broadcast's next retry when another try could work.
/// Without Meta's code nobody knows whether the message went out, so it isn't tried again.
pub async fn record_failure(message: &mut Message, error: Option<String>, code: Option<i64>) -> laravel::Result<()> {
    let campaign = campaign_of(message).await?;
    let may_retry =
        matches!(message.status, MessageStatus::Queued | MessageStatus::Sent) && code.is_some_and(is_temporary);
    let wait = campaign
        .as_ref()
        .filter(|_| may_retry)
        .and_then(|campaign| campaign.retry_wait(message.attempts));

    db::transaction(async |_| {
        update!(message {
            status: MessageStatus::Failed,
            error: error,
            error_code: code,
            retry_at: wait.map(|hours| laravel::now().timestamp() + hours.hours()),
        })
        .await?;

        match &campaign {
            Some(campaign) if wait.is_none() => Box::pin(settle_failure(campaign, message)).await,
            _ => Ok(()),
        }
    })
    .await
}

/// Gives up on a failed message that was waiting for a retry.
pub async fn abandon_retry(campaign: &Campaign, message: &mut Message, reason: &str) -> laravel::Result<()> {
    let error = message.error.clone().unwrap_or_default();

    update!(message {
        error: format!("{error} Not tried again: {reason}").trim().to_owned(),
        retry_at: None::<Timestamp>,
    })
    .await?;

    settle_failure(campaign, message).await
}

async fn settle_failure(campaign: &Campaign, message: &Message) -> laravel::Result<()> {
    outgoing_webhooks::contact_changes(message.company_id, &[message.contact_id], async {
        tag_contact(campaign, message).await?;

        if campaign.unsubscribe_unreachable && message.error_code.is_some_and(|code| UNREACHABLE.contains(&code)) {
            update!(Contact::query().filter(Contact::id.eq(message.contact_id)) { subscribed: false }).await?;
        }

        Ok(())
    })
    .await
}

async fn campaign_of(message: &Message) -> laravel::Result<Option<Campaign>> {
    match message.campaign_id {
        Some(id) => Campaign::find(id).await,
        None => Ok(None),
    }
}

async fn tag_contact(campaign: &Campaign, message: &Message) -> laravel::Result<()> {
    let mut tag_ids = campaign.tags_for(message.status);
    tag_ids.sort_unstable();
    tag_ids.dedup();
    if tag_ids.is_empty() {
        return Ok(());
    }

    let rows: Vec<_> = tag_ids
        .into_iter()
        .map(|tag_id| db::values! { contact_id: message.contact_id, tag_id: tag_id })
        .collect();
    // Two results for one contact can arrive at the same time...
    db::table("contact_tag").insert_or_ignore(rows).await?;

    Ok(())
}
