use laravel::inertia;
use laravel::prelude::*;

use crate::actions::outgoing_webhooks;
use crate::models::{Webhook, WebhookDelivery};

pub async fn store(webhook: Webhook, webhook_delivery: WebhookDelivery) -> laravel::Result<Redirect> {
    if !webhook.active {
        inertia::flash("error", "Switch the webhook on before you retry.")?;
    } else if outgoing_webhooks::retry(webhook_delivery).await? {
        inertia::flash("success", "The event is on its way again.")?;
    } else {
        inertia::flash("error", "Only failed deliveries can be retried.")?;
    }

    Ok(Redirect::back())
}
