use laravel::event::{Event, listener};
use laravel::model::{Created, Updated};

use crate::actions::{outgoing_webhooks, replies};
use crate::events::ExampleEvent;
use crate::models::{Direction, Message, MessageStatus};

#[listener]
pub async fn handle_example(event: Event<ExampleEvent>) {
    tracing::info!(id = event.id, "Example event received");
}

/// A problem with a company's webhooks or reports must not stop its messages, so these listeners only report their
/// errors.
#[listener]
pub async fn announce_received_message(event: Event<Created<Message>>) {
    if event.model.direction == Direction::Inbound
        && let Err(error) = outgoing_webhooks::message_received(&event.model).await
    {
        laravel::report(error);
    }
}

#[listener]
pub async fn count_reply(event: Event<Created<Message>>) {
    if event.model.direction == Direction::Inbound
        && let Err(error) = Box::pin(replies::record(&event.model)).await
    {
        laravel::report(error);
    }
}

#[listener]
pub async fn announce_message_status(event: Event<Updated<Message>>) {
    let message = &event.model;

    if message.direction == Direction::Outbound
        && message.status != MessageStatus::Queued
        && event.changes.has(Message::status)
        && let Err(error) = outgoing_webhooks::message_status(message).await
    {
        laravel::report(error);
    }
}
