use app::jobs::SendMessage;
use app::models::{
    AutoReply, Campaign, Company, Contact, Conversation, ConversationStatus, Direction, Message, MessageStatus,
    MessageTemplate, TemplateStatus,
};
use hmac::{Hmac, KeyInit, Mac};
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use sha2::Sha256;

const SECRET: &str = "app-secret";

fn app_with_whatsapp() -> Application {
    app::testing::configure()
        .with_envs([("WHATSAPP_VERIFY_TOKEN", "verify-me"), ("WHATSAPP_APP_SECRET", SECRET)])
        .create()
}

fn signature(payload: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
    mac.update(payload.as_bytes());

    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

async fn deliver(app: &Application, payload: serde_json::Value) -> TestResponse {
    let payload = payload.to_string();

    app.post("/api/webhooks/whatsapp")
        .header("content-type", "application/json")
        .header("x-hub-signature-256", signature(&payload))
        .body(payload)
        .await
}

fn messages_change(value: serde_json::Value) -> serde_json::Value {
    json!({ "entry": [{ "changes": [{ "field": "messages", "value": value }] }] })
}

#[laravel::test(app = app_with_whatsapp)]
async fn meta_can_verify_the_webhook(app: Application) {
    app.get("/api/webhooks/whatsapp?hub.mode=subscribe&hub.verify_token=verify-me&hub.challenge=1158201444")
        .await
        .assert_ok()
        .assert_see("1158201444");

    app.get("/api/webhooks/whatsapp?hub.mode=subscribe&hub.verify_token=wrong&hub.challenge=1")
        .await
        .assert_status(403);
}

#[laravel::test(app = app_with_whatsapp)]
async fn unsigned_payloads_are_rejected(app: Application) {
    app.post("/api/webhooks/whatsapp")
        .header("content-type", "application/json")
        .header("x-hub-signature-256", "sha256=00")
        .body(r#"{"entry":[]}"#)
        .await
        .assert_status(401);
}

#[laravel::test(app = app_with_whatsapp)]
async fn delivery_receipts_update_the_message(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let campaign = Campaign::factory().recycle(&company).create().await?;
    let message = create!(Message {
        company: &company,
        contact: Contact::factory().recycle(&company),
        campaign: &campaign,
        direction: Direction::Outbound,
        body: "Hello",
        status: MessageStatus::Sent,
        wa_message_id: "wamid.1",
    })
    .await?;

    deliver(
        &app,
        messages_change(json!({ "statuses": [{ "id": "wamid.1", "status": "read" }] })),
    )
    .await
    .assert_ok();
    deliver(
        &app,
        messages_change(json!({ "statuses": [{ "id": "wamid.1", "status": "delivered" }] })),
    )
    .await
    .assert_ok();

    assert_eq!(Message::find_or_fail(message.id).await?.status, MessageStatus::Read);

    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn replies_are_recorded_and_stop_unsubscribes(app: Application) -> laravel::Result<()> {
    let _company = Company::factory().create().await?;
    let payload = messages_change(json!({
        "contacts": [{ "wa_id": "919876543210", "profile": { "name": "Asha" } }],
        "messages": [{ "id": "wamid.in.1", "from": "919876543210", "type": "text", "text": { "body": "stop" } }],
    }));

    deliver(&app, payload.clone()).await.assert_ok();
    deliver(&app, payload).await.assert_ok();

    let contact = Contact::first_where(Contact::phone.eq("919876543210"))
        .await?
        .expect("the sender was saved");
    assert_eq!(contact.name, "Asha");
    assert!(!contact.subscribed);
    app.assert_database_count("messages", 1).await;
    app.assert_database_has(
        "messages",
        json!({ "contact_id": contact.id, "direction": "inbound", "body": "stop" }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn template_reviews_update_the_template(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let template = create!(MessageTemplate::factory() { meta_template_id: "987" })
        .recycle(&company)
        .await?;

    deliver(
        &app,
        json!({ "entry": [{ "changes": [{
            "field": "message_template_status_update",
            "value": { "event": "REJECTED", "message_template_id": 987, "reason": "INVALID_FORMAT" },
        }] }] }),
    )
    .await
    .assert_ok();

    let template = MessageTemplate::find_or_fail(template.id).await?;
    assert_eq!(template.status, TemplateStatus::Rejected);
    assert_eq!(template.rejection_reason.as_deref(), Some("INVALID_FORMAT"));

    Ok(())
}

fn text_from(phone: &str, id: &str, body: &str) -> serde_json::Value {
    messages_change(json!({
        "contacts": [{ "wa_id": phone, "profile": { "name": "Asha" } }],
        "messages": [{ "id": id, "from": phone, "type": "text", "text": { "body": body } }],
    }))
}

#[laravel::test(app = app_with_whatsapp)]
async fn replies_open_an_unread_conversation_and_reopen_closed_ones(app: Application) -> laravel::Result<()> {
    let _company = Company::factory().create().await?;
    deliver(&app, text_from("919876543210", "wamid.in.1", "Hi there"))
        .await
        .assert_ok();

    let contact = Contact::first_where(Contact::phone.eq("919876543210"))
        .await?
        .expect("the sender was saved");
    let mut conversation = Conversation::first_where(Conversation::contact_id.eq(contact.id))
        .await?
        .expect("a conversation was opened");
    assert!(conversation.unread);
    assert!(conversation.can_send_text());

    update!(conversation {
        status: ConversationStatus::Closed,
        unread: false
    })
    .await?;

    deliver(&app, text_from("919876543210", "wamid.in.2", "One more thing"))
        .await
        .assert_ok();

    let conversation = Conversation::find_or_fail(conversation.id).await?;
    assert_eq!(conversation.status, ConversationStatus::Open);
    assert!(conversation.unread);
    app.assert_database_count("conversations", 1).await;

    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn matching_messages_get_an_auto_reply(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let queue = queue::fake();
    let auto_reply = AutoReply::factory().recycle(&company).create().await?;
    create!(AutoReply::factory().inactive() { keyword: "price" })
        .recycle(&company)
        .await?;

    deliver(
        &app,
        text_from("919876543210", "wamid.in.1", "What are your HOURS today?"),
    )
    .await
    .assert_ok();
    deliver(&app, text_from("919876543210", "wamid.in.2", "What's the price?"))
        .await
        .assert_ok();

    queue.assert_pushed_times::<SendMessage>(1);
    app.assert_database_has(
        "messages",
        json!({ "direction": "outbound", "body": auto_reply.reply, "user_id": null, "message_template_id": null }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn opting_out_never_triggers_an_auto_reply_and_start_resubscribes(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let queue = queue::fake();
    create!(AutoReply::factory() { keyword: "stop" })
        .recycle(&company)
        .await?;

    deliver(&app, text_from("919876543210", "wamid.in.1", "STOP"))
        .await
        .assert_ok();
    queue.assert_nothing_pushed();

    deliver(&app, text_from("919876543210", "wamid.in.2", "start"))
        .await
        .assert_ok();

    let contact = Contact::first_where(Contact::phone.eq("919876543210"))
        .await?
        .expect("the sender was saved");
    assert!(contact.subscribed);

    Ok(())
}
