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
}

#[job(name = "campaigns.queue", tries = 5, backoff = [10.seconds(), 1.minutes()], timeout = 10.minutes())]
impl QueueBroadcast {
    async fn handle(self) -> laravel::Result<()> {
        let mut messages = self.campaign.messages().lazy_by_id(500);
        let mut position = 0;

        while let Some(message) = messages.try_next().await? {
            // Spread out, so that one company's large broadcast leaves room for the others...
            let due = self.starts_at + sending_time(position);
            position += 1;

            if message.status == MessageStatus::Queued {
                SendMessage { message }
                    .dispatch()
                    .on_queue(BROADCASTS)
                    .delay(due)
                    .await?;
            }
        }

        Ok(())
    }
}
