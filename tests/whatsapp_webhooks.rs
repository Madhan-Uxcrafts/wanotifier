use app::jobs::{DownloadMedia, SendMessage};
use app::models::{
    AutoReply, AutoReplyRun, Campaign, Company, CompanyStatus, Contact, Conversation, ConversationStatus, Direction,
    Message, MessageContent, MessageStatus, MessageTemplate, ReceivedContent, TemplateStatus, TemplateValues,
    WhatsAppAccount,
};
use hmac::{Hmac, KeyInit, Mac};
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use sha2::Sha256;

const SECRET: &str = "app-secret";

async fn connected_company(phone_number_id: &str) -> laravel::Result<Company> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() {
        company: &company,
        phone_number_id: phone_number_id,
        business_account_id: "2002",
        app_secret: SECRET,
    })
    .await?;

    Ok(company)
}

fn signature(payload: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
    mac.update(payload.as_bytes());

    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

fn webhook(company: &Company) -> String {
    format!("/api/webhooks/whatsapp/{}", company.slug)
}

async fn deliver(app: &Application, company: &Company, payload: serde_json::Value) -> TestResponse {
    let payload = payload.to_string();

    app.post(webhook(company))
        .header("content-type", "application/json")
        .header("x-hub-signature-256", signature(&payload))
        .body(payload)
        .await
}

fn messages_change(mut value: serde_json::Value) -> serde_json::Value {
    value["metadata"] = json!({ "phone_number_id": "1001" });

    json!({ "entry": [{ "id": "2002", "changes": [{ "field": "messages", "value": value }] }] })
}

#[laravel::test]
async fn meta_can_verify_each_companys_webhook(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
    let other = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &other, verify_token: "other-token" }).await?;
    let unconnected = Company::factory().create().await?;

    for (company, token, status) in [
        (&company, "verify-me", 200),
        (&company, "other-token", 403),
        (&company, "", 403),
        (&other, "other-token", 200),
        (&unconnected, "", 404),
    ] {
        let query = format!("hub.mode=subscribe&hub.verify_token={token}&hub.challenge=1158201444");
        let response = app.get(format!("{}?{query}", webhook(company))).await;

        response.assert_status(status);
        if status == 200 {
            response.assert_see("1158201444");
        }
    }

    Ok(())
}

#[laravel::test]
async fn payloads_must_be_signed_with_the_companys_own_secret(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &company, app_secret: "another-secret" }).await?;

    deliver(&app, &company, json!({ "entry": [] })).await.assert_status(401);
    app.post(webhook(&company))
        .header("content-type", "application/json")
        .body(r#"{"entry":[]}"#)
        .await
        .assert_status(401);

    Ok(())
}

#[laravel::test]
async fn a_company_cannot_report_on_another_companys_account(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
    let theirs = connected_company("3003").await?;
    let message = create!(Message {
        company: &theirs,
        contact: Contact::factory().recycle(&theirs),
        direction: Direction::Outbound,
        body: "Hello",
        status: MessageStatus::Sent,
        wa_message_id: "wamid.theirs",
    })
    .await?;
    let template = create!(MessageTemplate::factory() { name: "welcome", meta_template_id: "987" })
        .recycle(&theirs)
        .await?;

    // Signed by `company`, but about the other company's message and template...
    deliver(
        &app,
        &company,
        messages_change(json!({ "statuses": [{ "id": "wamid.theirs", "status": "failed" }] })),
    )
    .await
    .assert_ok();
    deliver(
        &app,
        &company,
        json!({ "entry": [{ "id": "2002", "changes": [{
            "field": "message_template_status_update",
            "value": { "event": "REJECTED", "message_template_id": 987, "message_template_name": "welcome" },
        }] }] }),
    )
    .await
    .assert_ok();
    assert_eq!(Message::find_or_fail(message.id).await?.status, MessageStatus::Sent);
    assert_eq!(
        MessageTemplate::find_or_fail(template.id).await?.status,
        template.status
    );

    // Sent to the other company's webhook, but about this company's number...
    deliver(&app, &theirs, text_from("919876543210", "wamid.in.1", "Hi"))
        .await
        .assert_ok();
    app.assert_database_missing("messages", json!({ "direction": "inbound" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn the_same_person_can_write_to_two_companies(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
    let other = Company::factory().create().await?;
    let theirs = create!(Contact {
        company: &other,
        name: "Their Asha",
        phone: "919876543210"
    })
    .await?;
    AutoReply::factory().recycle(&other).create().await?;

    deliver(
        &app,
        &company,
        text_from("919876543210", "wamid.in.1", "What are your hours?"),
    )
    .await
    .assert_ok();

    app.assert_database_has("contacts", json!({ "company_id": company.id, "name": "Asha" }))
        .await;
    app.assert_database_count("messages", 1).await;
    app.assert_database_has("messages", json!({ "company_id": company.id, "direction": "inbound" }))
        .await;
    assert_eq!(Contact::find_or_fail(theirs.id).await?.name, "Their Asha");

    Ok(())
}

#[laravel::test]
async fn delivery_receipts_update_the_message(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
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
        &company,
        messages_change(json!({ "statuses": [{ "id": "wamid.1", "status": "read" }] })),
    )
    .await
    .assert_ok();
    deliver(
        &app,
        &company,
        messages_change(json!({ "statuses": [{ "id": "wamid.1", "status": "delivered" }] })),
    )
    .await
    .assert_ok();

    assert_eq!(Message::find_or_fail(message.id).await?.status, MessageStatus::Read);

    Ok(())
}

#[laravel::test]
async fn replies_are_recorded_and_stop_unsubscribes(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
    let payload = messages_change(json!({
        "contacts": [{ "wa_id": "919876543210", "profile": { "name": "Asha" } }],
        "messages": [{ "id": "wamid.in.1", "from": "919876543210", "type": "text", "text": { "body": "stop" } }],
    }));

    deliver(&app, &company, payload.clone()).await.assert_ok();
    deliver(&app, &company, payload).await.assert_ok();

    let contact = Contact::first_where(Contact::phone.eq("919876543210"))
        .await?
        .expect("the sender was saved");
    assert!(!contact.saved);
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

#[laravel::test]
async fn template_reviews_update_the_template(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
    let template = create!(MessageTemplate::factory() { meta_template_id: "987" })
        .recycle(&company)
        .await?;

    deliver(
        &app,
        &company,
        json!({ "entry": [{ "id": "2002", "changes": [{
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

#[laravel::test]
async fn replies_open_an_unread_conversation_and_reopen_closed_ones(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
    deliver(&app, &company, text_from("919876543210", "wamid.in.1", "Hi there"))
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

    deliver(
        &app,
        &company,
        text_from("919876543210", "wamid.in.2", "One more thing"),
    )
    .await
    .assert_ok();

    let conversation = Conversation::find_or_fail(conversation.id).await?;
    assert_eq!(conversation.status, ConversationStatus::Open);
    assert!(conversation.unread);
    app.assert_database_count("conversations", 1).await;

    Ok(())
}

#[laravel::test]
async fn matching_messages_get_an_auto_reply(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
    let queue = queue::fake();
    AutoReply::factory().recycle(&company).create().await?;
    create!(AutoReply::factory().inactive() { keywords: Json(vec!["price".to_owned()]) })
        .recycle(&company)
        .await?;

    deliver(
        &app,
        &company,
        text_from("919876543210", "wamid.in.1", "What are your HOURS today?"),
    )
    .await
    .assert_ok();
    deliver(
        &app,
        &company,
        text_from("919876543210", "wamid.in.2", "What's the price?"),
    )
    .await
    .assert_ok();

    queue.assert_pushed_times::<SendMessage>(1);
    app.assert_database_has(
        "messages",
        json!({ "direction": "outbound", "body": "We're open 9am to 6pm, Monday to Saturday.", "user_id": null, "message_template_id": null }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn opting_out_never_triggers_an_auto_reply_and_start_resubscribes(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
    let queue = queue::fake();
    create!(AutoReply::factory() { keywords: Json(vec!["stop".to_owned()]) })
        .recycle(&company)
        .await?;

    deliver(&app, &company, text_from("919876543210", "wamid.in.1", "STOP"))
        .await
        .assert_ok();
    queue.assert_nothing_pushed();

    deliver(&app, &company, text_from("919876543210", "wamid.in.2", "start"))
        .await
        .assert_ok();

    let contact = Contact::first_where(Contact::phone.eq("919876543210"))
        .await?
        .expect("the sender was saved");
    assert!(contact.subscribed);

    Ok(())
}

#[laravel::test]
async fn a_suspended_company_records_opt_outs_but_never_auto_replies(app: Application) -> laravel::Result<()> {
    let mut company = connected_company("1001").await?;
    update!(company {
        status: CompanyStatus::Suspended
    })
    .await?;
    let queue = queue::fake();
    AutoReply::factory().recycle(&company).create().await?;

    for (id, body) in [("wamid.in.1", "What are your HOURS today?"), ("wamid.in.2", "STOP")] {
        deliver(&app, &company, text_from("919876543210", id, body))
            .await
            .assert_ok();
    }

    queue.assert_nothing_pushed();
    assert!(!Contact::query().first_or_fail().await?.subscribed);

    Ok(())
}

async fn receive(
    app: &Application,
    company: &Company,
    id: &str,
    content: serde_json::Value,
) -> laravel::Result<Message> {
    let mut message = content;
    message["id"] = json!(id);
    message["from"] = json!("919876543210");
    deliver(app, company, messages_change(json!({ "messages": [message] })))
        .await
        .assert_ok();

    Ok(Message::first_where(Message::wa_message_id.eq(id))
        .await?
        .expect("the message was saved"))
}

#[laravel::test]
async fn files_places_and_contact_cards_are_recorded(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
    let queue = queue::fake();

    for (index, (content, body)) in [
        (
            json!({ "type": "image", "image": { "id": "5", "mime_type": "image/jpeg", "caption": "Is this in stock?" } }),
            "Photo: Is this in stock?",
        ),
        (
            json!({ "type": "audio", "audio": { "id": "6", "mime_type": "audio/ogg; codecs=opus", "voice": true } }),
            "Audio",
        ),
        (
            json!({ "type": "document", "document": { "id": "7", "mime_type": "application/pdf", "filename": "receipt.pdf" } }),
            "Document: receipt.pdf",
        ),
        (
            json!({ "type": "sticker", "sticker": { "id": "8", "mime_type": "image/webp", "animated": true } }),
            "Sticker",
        ),
        (
            json!({ "type": "location", "location": { "latitude": 40.78, "longitude": -73, "name": "Museum" } }),
            "Location: Museum",
        ),
        (
            json!({ "type": "contacts", "contacts": [{ "name": { "formatted_name": "Ravi" }, "phones": [{ "phone": "+91 1" }] }] }),
            "Contact: Ravi",
        ),
        (json!({ "type": "reaction", "reaction": { "emoji": "x" } }), "[reaction]"),
    ]
    .into_iter()
    .enumerate()
    {
        let message = receive(&app, &company, &format!("wamid.{index}"), content).await?;
        assert_eq!(message.body, body);
    }

    queue.assert_pushed_times::<DownloadMedia>(4);

    Ok(())
}

#[laravel::test]
async fn choosing_a_button_or_option_shows_its_title_and_can_trigger_a_reply(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
    let queue = queue::fake();
    AutoReply::factory().recycle(&company).create().await?;

    let button = json!({ "type": "interactive", "interactive": { "type": "button_reply", "button_reply": { "id": "b1", "title": "Opening hours" } } });
    let option = json!({ "type": "interactive", "interactive": { "type": "list_reply", "list_reply": { "id": "r1", "title": "Something else" } } });
    let message = receive(&app, &company, "wamid.1", button).await?;
    assert_eq!(message.body, "Opening hours");
    assert_eq!(
        message.received,
        Some(ReceivedContent::Choice {
            id: "b1".into(),
            title: "Opening hours".into()
        })
    );
    assert_eq!(receive(&app, &company, "wamid.2", option).await?.body, "Something else");

    queue.assert_pushed_times::<SendMessage>(1);
    app.assert_database_count("auto_reply_runs", 1).await;

    Ok(())
}

#[laravel::test]
async fn an_auto_reply_that_cannot_answer_says_why_in_its_log(app: Application) -> laravel::Result<()> {
    let mut company = connected_company("1001").await?;
    let queue = queue::fake();
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;
    create!(AutoReply::factory() {
        content: None::<MessageContent>,
        message_template_id: template.id,
        template_values: TemplateValues::from(vec!["{name}".to_owned()]),
    })
    .recycle(&company)
    .await?;

    deliver(&app, &company, text_from("919876543210", "wamid.1", "hours?"))
        .await
        .assert_ok();
    app.assert_database_has(
        "messages",
        json!({ "direction": "outbound", "body": "Hello Asha, thanks for being with us!", "user_id": null }),
    )
    .await;

    update!(company {
        daily_template_limit: 1
    })
    .await?;
    deliver(&app, &company, text_from("919876543210", "wamid.2", "hours?"))
        .await
        .assert_ok();
    template.delete().await?;
    deliver(&app, &company, text_from("919876543210", "wamid.3", "hours?"))
        .await
        .assert_ok();

    queue.assert_pushed_times::<SendMessage>(1);
    let runs = AutoReplyRun::query().order_by(AutoReplyRun::id).get().await?;
    assert_eq!(runs.len(), 3);
    assert!(runs[0].error.is_none() && runs[0].message_id.is_some());
    assert!(runs[1].error.as_deref().is_some_and(|error| error.contains("limit")));
    assert!(runs[2].error.as_deref().is_some_and(|error| error.contains("deleted")));

    Ok(())
}

#[laravel::test]
async fn keywords_are_not_answered_after_unsubscribing(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = connected_company("1001").await?;
    AutoReply::factory().recycle(&company).create().await?;
    let write = async |id: &str, body: &str| {
        let message = json!({ "id": id, "from": "919876543210", "type": "text", "text": { "body": body } });
        deliver(&app, &company, messages_change(json!({ "messages": [message] })))
            .await
            .assert_ok();
    };

    write("wamid.1", "your hours?").await;
    write("wamid.2", "STOP").await;
    write("wamid.3", "your hours?").await;
    queue.assert_pushed_times::<SendMessage>(1);
    assert_eq!(AutoReplyRun::query().count().await?, 1);

    // The first answer is still in the queue when they opt out...
    let answer = Message::first_where(Message::direction.eq(Direction::Outbound))
        .await?
        .or_abort(404)?;
    app.job(SendMessage {
        message: answer.clone(),
    })
    .await
    .assert_succeeded();
    let answer = Message::find_or_fail(answer.id).await?;
    assert_eq!(answer.status, MessageStatus::Failed);
    assert!(answer.error.is_some_and(|error| error.contains("opted out")));

    write("wamid.4", "START").await;
    write("wamid.5", "your hours?").await;
    queue.assert_pushed_times::<SendMessage>(2);

    Ok(())
}

#[laravel::test]
async fn delivery_updates_without_a_conversation_are_recorded(app: Application) -> laravel::Result<()> {
    let company = connected_company("1001").await?;
    let message = create!(Message {
        company: &company,
        contact: Contact::factory().recycle(&company),
        direction: Direction::Outbound,
        body: "Hello",
        status: MessageStatus::Sent,
        wa_message_id: "wamid.voice",
    })
    .await?;
    let update = |status: &str| {
        json!({
            "id": "wamid.voice",
            "status": status,
            "timestamp": "1798450000",
            "recipient_id": "919876543210",
            "recipient_user_id": "IN.13491208655302741918",
        })
    };
    let mut delivered = update("delivered");
    delivered["pricing"] = json!({
        "billable": false,
        "pricing_model": "PMP",
        "type": "free_customer_service",
        "category": "service",
        "subtype": "free_tier",
    });

    for status in [delivered, update("read"), update("played")] {
        deliver(&app, &company, messages_change(json!({ "statuses": [status] })))
            .await
            .assert_ok();
    }

    let message = Message::find_or_fail(message.id).await?;
    assert_eq!(message.status, MessageStatus::Read);
    assert_eq!(message.billable, Some(false));
    assert_eq!(message.pricing_category.as_deref(), Some("service"));

    Ok(())
}
