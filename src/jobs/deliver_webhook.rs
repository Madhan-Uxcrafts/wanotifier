use laravel::queue::{Attempt, Queueable, job};

use crate::actions::outgoing_webhooks;
use crate::models::WebhookDelivery;

/// Posts one event to a company's webhook, and tries again later if the address has a passing problem.
#[derive(Queueable)]
pub struct DeliverWebhook {
    pub delivery: WebhookDelivery,
}

#[job(name = "webhooks.deliver", tries = 4, backoff = 1.minutes())]
impl DeliverWebhook {
    async fn handle(self, attempt: &Attempt) -> laravel::Result<()> {
        if let Some(delay) = outgoing_webhooks::attempt(self.delivery, attempt.number()).await? {
            attempt.release(delay);
        }

        Ok(())
    }

    async fn failed(self, _error: &laravel::Error) -> laravel::Result<()> {
        let mut delivery = self.delivery;

        outgoing_webhooks::fail(&mut delivery, "Something went wrong on our side.").await
    }
}
