use app::actions::logs;
use app::jobs::DeliverWebhook;
use app::models::{
    ApiKey, Company, CompanyStatus, Contact, DeliveryStatus, Direction, Message, MessageStatus, Role, TriggerRequest,
    User, Webhook, WebhookDelivery, WebhookEvent, WhatsAppAccount,
};
use app::services::webhooks::{is_blocked, post, signature};
use hmac::{Hmac, KeyInit, Mac};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use sha2::Sha256;

const HOOK: &str = "hooks.example.com/*";

async fn delivery(webhook: &Webhook) -> laravel::Result<WebhookDelivery> {
    create!(WebhookDelivery {
        webhook: webhook,
        delivery_id: "delivery-1",
        event: WebhookEvent::ContactCreated,
        payload: r#"{"id":"delivery-1"}"#,
    })
    .await
}

async fn message(company: &Company, direction: Direction, status: MessageStatus) -> laravel::Result<Message> {
    create!(Message {
        company: company,
        contact: Contact::factory().recycle(company),
        direction,
        body: "Hello",
        status,
    })
    .await
}

async fn events() -> laravel::Result<Vec<WebhookEvent>> {
    let deliveries = WebhookDelivery::query().order_by(WebhookDelivery::id).get().await?;

    Ok(deliveries.into_iter().map(|delivery| delivery.event).collect())
}

#[laravel::test]
async fn messages_are_announced_with_a_signature(app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let company = Company::factory().create().await?;
    create!(Webhook::factory() { secret: "a-long-enough-secret" })
        .recycle(&company)
        .await?;

    message(&company, Direction::Inbound, MessageStatus::Received).await?;
    let mut sent = message(&company, Direction::Outbound, MessageStatus::Queued).await?;
    update!(sent {
        status: MessageStatus::Sent
    })
    .await?;
    update!(sent {
        wa_message_id: "wamid.1"
    })
    .await?;

    assert_eq!(
        events().await?,
        [WebhookEvent::MessageReceived, WebhookEvent::MessageStatus]
    );
    http.assert_sent_count(2);
    let delivery = WebhookDelivery::query()
        .order_by(WebhookDelivery::id)
        .first_or_fail()
        .await?;
    assert_eq!(delivery.status, DeliveryStatus::Delivered);
    http.assert_sent(|request| {
        let header = |name| request.header(name).unwrap_or_default().to_owned();
        let expected = signature(
            "a-long-enough-secret",
            &header("x-webhook-timestamp"),
            &delivery.payload,
        );

        header("x-webhook-id") == delivery.delivery_id
            && header("x-webhook-event") == "message.received"
            && header("x-webhook-signature") == format!("sha256={expected}")
            && request.data()["data"]["message"]["text"] == "Hello"
    });
    drop(app);

    Ok(())
}

#[laravel::test]
async fn contact_events_come_from_the_app_and_the_api(app: Application) -> laravel::Result<()> {
    let _http = client::fake();
    let company = Company::factory().create().await?;
    Webhook::factory().recycle(&company).create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let token = ApiKey::generate();
    create!(ApiKey {
        company: &company,
        name: "Shop",
        token_hash: ApiKey::hash(&token),
        last_four: "abcd"
    })
    .await?;

    app.post(format!("/{}/contacts", company.slug))
        .acting_as(&owner)
        .json(json!({ "first_name": "Asha", "phone": "919876543210", "subscribed": true }))
        .await
        .assert_redirect();
    let save = async |body: serde_json::Value| app.post("/api/v1/contacts").token(&token).json(body).await;
    save(json!({ "phone": "919876543211" })).await.assert_created();
    save(json!({ "phone": "919876543211", "tags": ["vip"] }))
        .await
        .assert_ok();
    // Nothing changes here, so nothing is announced...
    save(json!({ "phone": "919876543211", "tags": ["vip"] }))
        .await
        .assert_ok();

    let ids: Vec<i64> = company
        .contacts()
        .get()
        .await?
        .iter()
        .map(|contact| contact.id)
        .collect();
    app.post(format!("/{}/contacts/bulk-actions", company.slug))
        .acting_as(&owner)
        .json(json!({ "action": "unsubscribe", "contact_ids": ids }))
        .await
        .assert_redirect();

    assert_eq!(
        events().await?,
        [
            WebhookEvent::ContactCreated,
            WebhookEvent::ContactCreated,
            WebhookEvent::ContactUpdated,
            WebhookEvent::ContactUpdated,
            WebhookEvent::ContactUpdated,
        ]
    );

    Ok(())
}

#[laravel::test]
async fn someone_new_who_writes_stop_is_added_and_then_changed(app: Application) -> laravel::Result<()> {
    let _http = client::fake();
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() {
        phone_number_id: "1001",
        business_account_id: "2002",
        app_secret: "app-secret",
    })
    .recycle(&company)
    .await?;
    Webhook::factory().recycle(&company).create().await?;
    let payload = json!({ "entry": [{ "id": "2002", "changes": [{ "field": "messages", "value": {
        "metadata": { "phone_number_id": "1001" },
        "messages": [{ "id": "wamid.1", "from": "919876543210", "type": "text", "text": { "body": "STOP" } }],
    } }] }] })
    .to_string();
    let mut mac = Hmac::<Sha256>::new_from_slice(b"app-secret").unwrap();
    mac.update(payload.as_bytes());

    app.post(format!("/api/webhooks/whatsapp/{}", company.slug))
        .header("content-type", "application/json")
        .header(
            "x-hub-signature-256",
            format!("sha256={}", hex::encode(mac.finalize().into_bytes())),
        )
        .body(payload)
        .await
        .assert_ok();

    let events = events().await?;
    assert_eq!(events[0], WebhookEvent::ContactCreated);
    assert!(events.contains(&WebhookEvent::MessageReceived));
    assert!(events.contains(&WebhookEvent::ContactUpdated));

    Ok(())
}

#[laravel::test]
async fn only_the_companys_own_active_webhooks_hear_about_an_event(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let mut company = Company::factory().create().await?;
    let other = Company::factory().create().await?;
    Webhook::factory().recycle(&other).create().await?;
    create!(Webhook::factory() { active: false }).recycle(&company).await?;
    create!(Webhook::factory() { events: vec![WebhookEvent::ContactCreated] })
        .recycle(&company)
        .await?;

    message(&company, Direction::Inbound, MessageStatus::Received).await?;
    Webhook::factory().recycle(&company).create().await?;
    update!(company {
        status: CompanyStatus::Suspended
    })
    .await?;
    message(&company, Direction::Inbound, MessageStatus::Received).await?;

    http.assert_nothing_sent();
    assert!(events().await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn passing_problems_are_retried_after_1_5_and_15_minutes(app: Application) -> laravel::Result<()> {
    let webhook = Webhook::factory().create().await?;
    let delivery = delivery(&webhook).await?;
    let job = || DeliverWebhook {
        delivery: delivery.clone(),
    };

    for (attempt, wait) in [(1, 1.minutes()), (2, 5.minutes()), (3, 15.minutes())] {
        let _http = client::fake().with(HOOK, 503);
        app.job(job()).attempt(attempt).await.assert_released_after(wait);
    }
    let _http = client::fake().with(HOOK, client::failed_connection());
    app.job(job()).attempt(4).await.assert_succeeded();

    let delivery = WebhookDelivery::find_or_fail(delivery.id).await?;
    assert_eq!(delivery.status, DeliveryStatus::Failed);
    assert_eq!(delivery.attempts, 4);

    Ok(())
}

#[laravel::test]
async fn only_passing_problems_are_retried(app: Application) -> laravel::Result<()> {
    let webhook = Webhook::factory().create().await?;

    for (status, retried) in [
        (408, true),
        (429, true),
        (500, true),
        (302, false),
        (400, false),
        (410, false),
    ] {
        let _http = client::fake().with(HOOK, status);
        let delivery = delivery(&webhook).await?;
        let result = app
            .job(DeliverWebhook {
                delivery: delivery.clone(),
            })
            .attempt(1)
            .await;

        let delivery = WebhookDelivery::find_or_fail(delivery.id).await?;
        if retried {
            result.assert_released_after(1.minutes());
            assert_eq!(delivery.status, DeliveryStatus::Pending);
        } else {
            result.assert_succeeded();
            assert_eq!(delivery.status, DeliveryStatus::Failed);
        }
        assert_eq!(delivery.response_status, Some(i32::from(status)));
        delivery.delete().await?;
    }

    Ok(())
}

#[laravel::test]
async fn private_addresses_are_never_called(app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;

    for url in [
        "http://example.com",
        "https://127.0.0.1/in",
        "https://169.254.169.254",
        "https://localhost",
    ] {
        app.post(format!("/{}/webhooks", company.slug))
            .acting_as(&owner)
            .json(json!({ "url": url, "events": ["message.received"], "active": true }))
            .await
            .assert_unprocessable();
    }

    // Even one that got into the database some other way...
    let webhook = create!(Webhook::factory() { url: "https://10.0.0.8/in" })
        .recycle(&company)
        .await?;
    let delivery = delivery(&webhook).await?;
    app.job(DeliverWebhook {
        delivery: delivery.clone(),
    })
    .attempt(1)
    .await
    .assert_succeeded();

    http.assert_nothing_sent();
    assert_eq!(
        WebhookDelivery::find_or_fail(delivery.id).await?.status,
        DeliveryStatus::Failed
    );

    Ok(())
}

/// Uses the real transport, which stops before it connects anywhere.
#[laravel::test]
async fn names_that_lead_to_a_private_address_are_never_called(_app: Application) {
    let error = post("https://localhost:9/in").stream().await.err().unwrap();

    assert!(is_blocked(&error.into()));
}

#[laravel::test]
async fn managers_can_retry_a_failed_delivery_with_the_same_id(app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let webhook = Webhook::factory().recycle(&company).create().await?;
    let mut failed = delivery(&webhook).await?;
    update!(failed {
        status: DeliveryStatus::Failed,
        attempts: 4
    })
    .await?;
    let retry = format!(
        "/{}/webhooks/{}/deliveries/{}/retry",
        company.slug, webhook.id, failed.id
    );

    app.post(&retry).acting_as(&owner).await.assert_redirect();
    // It has arrived now, so a second click sends nothing...
    app.post(&retry).acting_as(&owner).await.assert_redirect();

    http.assert_sent_count(1);
    http.assert_sent(|request| request.header("x-webhook-id") == Some("delivery-1"));
    let delivery = WebhookDelivery::find_or_fail(failed.id).await?;
    assert_eq!(delivery.status, DeliveryStatus::Delivered);
    assert_eq!(delivery.attempts, 5);

    Ok(())
}

#[laravel::test]
async fn managers_edit_webhooks_without_seeing_the_secret(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let mut form = json!({
        "url": "https://hooks.example.com/in",
        "events": ["message.received"],
        "secret": "a-long-enough-secret",
        "active": true,
    });

    app.post(format!("/{}/webhooks", company.slug))
        .acting_as(&owner)
        .json(form.clone())
        .await
        .assert_redirect();
    let webhook = Webhook::query().first_or_fail().await?;
    let uri = format!("/{}/webhooks/{}", company.slug, webhook.id);
    app.get(&uri)
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_dont_see("a-long-enough-secret")
        .assert_inertia()
        .component("Webhooks/Show")
        .equals("has_secret", true);
    let stored: String = laravel::db::table("webhooks")
        .value("secret")
        .await?
        .unwrap_or_default();
    assert!(!stored.is_empty() && !stored.contains("a-long-enough-secret"));

    // A blank field keeps the secret, and only the checkbox removes it...
    form["secret"] = json!("");
    app.put(&uri)
        .acting_as(&owner)
        .json(form.clone())
        .await
        .assert_redirect();
    assert!(Webhook::find_or_fail(webhook.id).await?.secret.is_some());
    form["remove_secret"] = json!(true);
    app.put(&uri).acting_as(&owner).json(form).await.assert_redirect();
    assert!(Webhook::find_or_fail(webhook.id).await?.secret.is_none());

    app.delete(&uri).acting_as(&owner).await.assert_redirect();
    app.assert_database_count("webhooks", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_company_cannot_reach_anothers_webhooks(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let own = Webhook::factory().recycle(&company).create().await?;
    let theirs = Webhook::factory().create().await?;
    let mut delivery = delivery(&theirs).await?;
    update!(delivery {
        status: DeliveryStatus::Failed
    })
    .await?;

    let uri = format!("/{}/webhooks/{}", company.slug, theirs.id);
    app.get(&uri).acting_as(&owner).await.assert_not_found();
    app.delete(&uri).acting_as(&owner).await.assert_not_found();
    for webhook in [&theirs, &own] {
        app.post(format!(
            "/{}/webhooks/{}/deliveries/{}/retry",
            company.slug, webhook.id, delivery.id
        ))
        .acting_as(&owner)
        .await
        .assert_not_found();
    }
    queue.assert_nothing_pushed();

    Ok(())
}

#[laravel::test]
async fn logs_are_deleted_after_30_days(_app: Application) -> laravel::Result<()> {
    let webhook = Webhook::factory().create().await?;
    let mut old = delivery(&webhook).await?;
    update!(old {
        created_at: laravel::now() - 31.days()
    })
    .await?;
    create!(WebhookDelivery {
        webhook: &webhook,
        delivery_id: "delivery-2",
        event: WebhookEvent::ContactCreated,
        payload: "{}",
    })
    .await?;

    logs::prune().await?;

    assert_eq!(WebhookDelivery::query().count().await?, 1);
    assert_eq!(TriggerRequest::query().count().await?, 0);

    Ok(())
}
