use laravel::queue::{Queueable, job};
use laravel::stream::TryStreamExt;
use laravel::time::Timestamp;

use crate::actions::campaigns::{BROADCASTS, sending_time};
use crate::jobs::SendMessage;
use crate::models::{MessageStatus, TriggerRequest};

/// Queues the messages of one request to a trigger that haven't gone out yet, so it can safely run again after an
/// interruption.
#[derive(Queueable)]
pub struct QueueTriggered {
    pub trigger_request: TriggerRequest,
    pub starts_at: Timestamp,
}

#[job(name = "triggers.queue", tries = 5, backoff = [10.seconds(), 1.minutes()], timeout = 10.minutes())]
impl QueueTriggered {
    async fn handle(self) -> laravel::Result<()> {
        let mut messages = self.trigger_request.messages().lazy_by_id(500);
        let mut position = 0;

        while let Some(message) = messages.try_next().await? {
            let due = self.starts_at + sending_time(position);
            position += 1;

            if message.status != MessageStatus::Queued {
                continue;
            }

            // A single message is usually urgent, such as an order update, but a long list can wait its turn...
            let job = SendMessage { message }.dispatch().delay(due);
            if self.trigger_request.queued > 1 {
                job.on_queue(BROADCASTS).await?;
            } else {
                job.await?;
            }
        }

        Ok(())
    }
}
