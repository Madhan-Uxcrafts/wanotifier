use laravel::db::{self, Json};
use laravel::model::{ModelList, update};
use laravel::time::Timestamp;

use crate::actions::campaign_results::abandon_retry;
use crate::actions::campaigns::queue_messages;
use crate::actions::sending_limits;
use crate::models::{Campaign, Company, Contact, Message, MessageStatus, PastFailure};

const BATCH: u64 = 500;

/// Queues the failed broadcast messages whose wait is over. Safe to run at the same time in several processes.
pub async fn retry_due() -> laravel::Result<()> {
    let campaigns = Campaign::query()
        .has_where(Campaign::messages, Message::retry_at.le(laravel::now().timestamp()))
        .order_by(Campaign::id)
        .get()
        .await?;

    for campaign in campaigns {
        loop {
            match retry_batch(&campaign).await {
                Ok(0) => break,
                Ok(_) => {}
                Err(error) => {
                    // One company's problem must not hold up the others...
                    laravel::report(error);
                    break;
                }
            }
        }
    }

    Ok(())
}

/// Takes the next messages that are due, and returns how many there were.
async fn retry_batch(campaign: &Campaign) -> laravel::Result<usize> {
    db::transaction(async |_| {
        // Only one process at a time gets past this, and the next one no longer sees these messages as due...
        let company = Company::query()
            .filter(Company::id.eq(campaign.company_id))
            .lock_for_update()
            .first_or_fail()
            .await?;
        let mut messages = campaign
            .messages()
            .filter(Message::status.eq(MessageStatus::Failed))
            .filter(Message::retry_at.le(laravel::now().timestamp()))
            .order_by(Message::id)
            .limit(BATCH)
            .get()
            .await?;
        let subscribed = Contact::query()
            .filter(Contact::id.is_in(messages.iter().map(|message| message.contact_id).collect::<Vec<_>>()))
            .filter(Contact::is_subscribed())
            .get()
            .await?
            .keys();
        let left = sending_limits::left(&company).await?;
        let mut retried = 0;

        for message in &mut messages {
            let reason = if company.is_suspended() {
                Some("this company is suspended.")
            } else if !subscribed.contains(&message.contact_id) {
                Some("this contact opted out.")
            } else if retried == left {
                Some("the company's sending limit was reached.")
            } else {
                None
            };

            match reason {
                Some(reason) => abandon_retry(campaign, message, reason).await?,
                None => {
                    queue_again(message).await?;
                    retried += 1;
                }
            }
        }

        if retried > 0 {
            let company = sending_limits::reserve(campaign.company_id, retried).await?;
            queue_messages(campaign, company, retried, true).await?;
        }

        Ok(messages.len())
    })
    .await
}

async fn queue_again(message: &mut Message) -> laravel::Result<()> {
    let mut past_failures = message.past_failures.to_vec();
    past_failures.push(PastFailure {
        failed_at: message.updated_at,
        error: message.error.clone(),
    });

    update!(message {
        status: MessageStatus::Queued,
        attempts += 1,
        past_failures: Json(past_failures),
        retry_at: None::<Timestamp>,
        error: None::<String>,
        error_code: None::<i64>,
        // Meta may report the earlier attempt's failure again, which says nothing about this one...
        wa_message_id: None::<String>,
    })
    .await?;

    Ok(())
}
