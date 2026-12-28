use laravel::model::update;
use laravel::queue::{Queueable, job};
use laravel::stream::TryStreamExt;
use laravel::time::Timestamp;

use crate::actions::campaigns::{BROADCASTS, sending_time};
use crate::jobs::SendMessage;
use crate::models::{Campaign, MessageStatus};

/// Queues every message of a launched broadcast that hasn't gone out yet, so it can safely run again after an
/// interruption.
#[derive(Queueable)]
pub struct QueueBroadcast {
    pub campaign: Campaign,
    pub starts_at: Timestamp,
    /// Whether it's only about the few messages that are queued again, which don't wait for the others' turns.
    #[serde(default)]
    pub retry: bool,
}

#[job(name = "campaigns.queue", tries = 5, backoff = [10.seconds(), 1.minutes()], timeout = 10.minutes())]
impl QueueBroadcast {
    async fn handle(self) -> laravel::Result<()> {
        let unqueued_since = self.campaign.unqueued_since;
        // Many retries at once dispatch several of these jobs, and the first one queues the messages of them all...
        if self.retry && unqueued_since.is_none() {
            return Ok(());
        }

        let mut messages = self.campaign.messages().lazy_by_id(500);
        let mut position = 0;

        while let Some(message) = messages.try_next().await? {
            let is_queued = message.status == MessageStatus::Queued;
            // Spread out, so that one company's large broadcast leaves room for the others...
            let due = self.starts_at + sending_time(position);
            if is_queued || !self.retry {
                position += 1;
            }

            if is_queued {
                SendMessage { message }
                    .dispatch()
                    .on_queue(BROADCASTS)
                    .delay(due)
                    .await?;
            }
        }

        // Leaves it set when more messages were saved while this ran...
        update!(Campaign::query()
            .filter(Campaign::id.eq(self.campaign.id) & Campaign::unqueued_since.eq(unqueued_since))
        {
            unqueued_since: None::<Timestamp>
        })
        .await?;

        Ok(())
    }
}
