use laravel::prelude::*;

use crate::models::{TriggerRequest, WebhookDelivery};

/// How long the logs of trigger requests and webhook deliveries stay. They hold personal details, so not forever.
const DAYS_KEPT: i64 = 30;

/// Runs every day.
pub async fn prune() -> laravel::Result<()> {
    let before = laravel::now().minus(DAYS_KEPT.days()).timestamp();

    TriggerRequest::query()
        .filter(TriggerRequest::created_at.lt(before))
        .delete()
        .await?;
    WebhookDelivery::query()
        .filter(WebhookDelivery::created_at.lt(before))
        .delete()
        .await?;

    Ok(())
}
