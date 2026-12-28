use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::{db, mail};

use crate::http::handlers::campaigns::show;
use crate::mail::BroadcastSummary;
use crate::models::{Campaign, Company, CompanyPolicy, Message, MessageStatus, User};

/// Notes which broadcasts have finished sending, and emails the summaries that are due.
pub async fn send_due() -> laravel::Result<()> {
    let campaigns = Campaign::query()
        .filter(Campaign::launched_at.is_not_null() & Campaign::summary_sent_at.is_null())
        .filter(Campaign::summary_after_hours.is_not_null())
        .order_by(Campaign::id)
        .get()
        .await?;

    for campaign in campaigns {
        if let Err(error) = summarize_when_due(campaign).await {
            laravel::report(error);
        }
    }

    Ok(())
}

async fn summarize_when_due(mut campaign: Campaign) -> laravel::Result<()> {
    if is_sending(&campaign).await? {
        // A message that was sent can still fail later and get a retry, which starts the wait again...
        update!(campaign {
            finished_at: None::<Timestamp>
        })
        .await?;

        return Ok(());
    }

    let now = laravel::now().timestamp();
    let finished_at = campaign.finished_at.unwrap_or(now);
    update!(campaign {
        finished_at: finished_at
    })
    .await?;

    let wait = campaign.summary_after_hours.unwrap_or_default().hours();
    if finished_at + wait > now {
        return Ok(());
    }

    db::transaction(async |_| {
        let claimed = update!(Campaign::query()
            .filter(Campaign::id.eq(campaign.id) & Campaign::summary_sent_at.is_null())
        {
            summary_sent_at: now
        })
        .await?;
        if claimed == 0 {
            return Ok(());
        }

        send(&campaign).await
    })
    .await
}

async fn is_sending(campaign: &Campaign) -> laravel::Result<bool> {
    if campaign.unqueued_since.is_some() {
        return Ok(true);
    }

    // A message still queued after a day lost its job, and must not hold the summary back forever...
    let queued =
        Message::status.eq(MessageStatus::Queued) & Message::updated_at.gt(laravel::now().timestamp() - 24.hours());

    campaign
        .messages()
        .filter(queued | Message::retry_at.is_not_null())
        .exists()
        .await
}

async fn send(campaign: &Campaign) -> laravel::Result<()> {
    let Some(user_id) = campaign.user_id else {
        return Ok(());
    };
    let user = User::find_or_fail(user_id).await?;
    let company = Company::find_or_fail(campaign.company_id).await?;
    // They may have left the company since...
    if !CompanyPolicy::view(&user, &company).await?.allowed() {
        return Ok(());
    }

    let counts = counts(campaign).await?;
    let count = |status| {
        counts
            .iter()
            .find(|(other, _)| *other == status)
            .map_or(0, |(_, count)| *count)
    };

    mail::to(&user)
        .queue(BroadcastSummary {
            title: campaign.title.clone(),
            company: company.name.clone(),
            recipients: counts.iter().map(|(_, count)| count).sum(),
            queued: count(MessageStatus::Queued),
            sent: count(MessageStatus::Sent),
            delivered: count(MessageStatus::Delivered),
            read: count(MessageStatus::Read),
            failed: count(MessageStatus::Failed),
            url: route!(show, &company, campaign)?,
        })
        .await?;

    Ok(())
}

/// How many of the broadcast's messages have each status now.
pub async fn counts(campaign: &Campaign) -> laravel::Result<Vec<(MessageStatus, u64)>> {
    let mut counts = Vec::new();
    for status in [
        MessageStatus::Queued,
        MessageStatus::Sent,
        MessageStatus::Delivered,
        MessageStatus::Read,
        MessageStatus::Failed,
    ] {
        let count = campaign.messages().filter(Message::status.eq(status)).count().await?;
        counts.push((status, count));
    }

    Ok(counts)
}
