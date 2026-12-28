use app::actions::campaign_retries::retry_due;
use app::actions::campaign_summaries::send_due;
use app::actions::webhooks::{self, Notification};
use app::jobs::{QueueBroadcast, SendMessage};
use app::mail::BroadcastSummary;
use app::models::{
    Campaign, Company, CompanyStatus, Contact, Direction, Message, MessageStatus, Role, Tag, TemplateSend, User,
    Webhook, WebhookDelivery, WebhookEvent, WhatsAppAccount,
};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::{mail, queue};

/// Meta's code for people who get too many marketing messages today, which passes.
const TOO_MANY: i64 = 131_049;
/// Its code for numbers that can't get the message at all.
const UNDELIVERABLE: i64 = 131_026;

#[laravel::test]
async fn temporary_failures_are_retried_until_the_retries_run_out(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();
    let Sent { company, message, .. } = Sent::create(vec![2, 5]).await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;

    fail(&message, TOO_MANY).await?;
    let failed = Message::find_or_fail(message.id).await?;
    assert_eq!(failed.status, MessageStatus::Failed);
    app.get(format!(
        "/{}/campaigns/{}",
        company.slug,
        failed.campaign_id.unwrap_or_default()
    ))
    .acting_as(&user)
    .await
    .assert_inertia()
    .equals("retrying", 1);

    app.travel(1.hour());
    retry_due().await?;
    queue.assert_nothing_pushed();

    app.travel(61.minutes());
    let (first, second) = tokio::join!(retry_due(), retry_due());
    first?;
    second?;
    queue.assert_pushed_times::<SendMessage>(1);
    let retried = Message::find_or_fail(message.id).await?;
    assert_eq!((retried.status, retried.attempts), (MessageStatus::Queued, 2));
    assert_eq!(retried.past_failures[0].error.as_deref(), Some("Meta's explanation"));
    assert_eq!(TemplateSend::query().sum(TemplateSend::messages).await?, Some(1));

    // Meta repeats itself about the first attempt, which must not count as a failure of the second...
    fail(&message, TOO_MANY).await?;
    assert_eq!(Message::find_or_fail(message.id).await?.status, MessageStatus::Queued);

    for (id, wait) in [("wamid.second", Some(5)), ("wamid.third", None)] {
        let sent = resent(&message, id).await?;
        fail(&sent, TOO_MANY).await?;
        let failed = Message::find_or_fail(message.id).await?;
        assert_eq!(failed.retry_at.is_some(), wait.is_some());
        app.travel(6.hours());
        retry_due().await?;
    }
    queue.assert_pushed_times::<SendMessage>(2);
    let failed = Message::find_or_fail(message.id).await?;
    assert_eq!((failed.status, failed.attempts), (MessageStatus::Failed, 3));

    Ok(())
}

#[laravel::test]
async fn failures_that_would_only_happen_again_are_not_retried(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();

    // An undeliverable number, a rejected template, and an unpaid account...
    for code in [UNDELIVERABLE, 132_001, 131_042] {
        let Sent { message, .. } = Sent::create(vec![1]).await?;
        fail(&message, code).await?;
        assert_eq!(Message::find_or_fail(message.id).await?.retry_at, None);
    }
    // Nor is a message that was already read, whatever Meta says about it afterwards...
    let Sent { message, .. } = Sent::create(vec![1]).await?;
    report(&message, json!({ "status": "read" })).await?;
    fail(&message, TOO_MANY).await?;

    app.travel(1.day());
    retry_due().await?;
    queue.assert_nothing_pushed();

    Ok(())
}

#[laravel::test]
async fn the_send_job_plans_a_retry_only_when_meta_says_it_may_pass(app: Application) -> laravel::Result<()> {
    for (code, attempts, tries_again) in [(130_429, 3, true), (UNDELIVERABLE, 1, false)] {
        let _http = client::fake().with(
            "graph.facebook.com/*",
            client::response()
                .status(400)
                .json(json!({ "error": { "message": "No", "code": code } })),
        );
        let Sent { mut message, .. } = Sent::create(vec![1]).await?;
        update!(message {
            status: MessageStatus::Queued,
            wa_message_id: None::<String>,
        })
        .await?;

        app.job(SendMessage {
            message: message.clone(),
        })
        .attempt(attempts)
        .await
        .assert_succeeded();

        let message = Message::find_or_fail(message.id).await?;
        assert_eq!(message.status, MessageStatus::Failed);
        assert_eq!(message.error_code, Some(code));
        assert_eq!(message.retry_at.is_some(), tries_again);
    }

    Ok(())
}

#[laravel::test]
async fn a_retry_checks_again_whether_it_may_send(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueBroadcast>();

    for reason in ["opted out", "suspended", "limit"] {
        let Sent {
            company,
            mut contact,
            message,
            mut campaign,
        } = Sent::create(vec![1]).await?;
        let tag = Tag::factory().recycle(&company).create().await?;
        update!(campaign { failed_tag_id: tag.id }).await?;
        fail(&message, TOO_MANY).await?;
        assert_eq!(tag.contacts().count().await?, 0);

        let mut company = company;
        match reason {
            "opted out" => update!(contact { subscribed: false }).await?,
            "suspended" => {
                update!(company {
                    status: CompanyStatus::Suspended
                })
                .await?
            }
            _ => {
                update!(company {
                    daily_template_limit: 0
                })
                .await?
            }
        };
        app.travel(2.hours());
        retry_due().await?;

        let message = Message::find_or_fail(message.id).await?;
        assert_eq!((message.status, message.attempts), (MessageStatus::Failed, 1));
        assert_eq!(message.retry_at, None);
        assert!(
            message.error.clone().unwrap_or_default().contains(reason),
            "{message:?}"
        );
        assert_eq!(tag.contacts().count().await?, 1);
    }
    queue.assert_nothing_pushed();
    app.assert_database_count("template_sends", 0).await;

    Ok(())
}

#[laravel::test]
async fn contacts_are_tagged_by_how_far_the_message_got(_app: Application) -> laravel::Result<()> {
    let Sent {
        company,
        contact,
        message,
        mut campaign,
    } = Sent::create(vec![]).await?;
    let tags = Tag::factory().count(4).recycle(&company).create().await?;
    update!(campaign {
        sent_tag_id: tags[0].id,
        delivered_tag_id: tags[1].id,
        read_tag_id: tags[2].id,
        failed_tag_id: tags[3].id,
    })
    .await?;
    contact.tags().attach(&tags[0]).await?;

    report(&message, json!({ "status": "delivered" })).await?;
    assert_eq!(contact.tags().count().await?, 2);
    report(&message, json!({ "status": "read" })).await?;
    report(&message, json!({ "status": "read" })).await?;
    assert_eq!(contact.tags().count().await?, 3);
    assert!(!contact.tags().get().await?.iter().any(|tag| tag.id == tags[3].id));

    Ok(())
}

#[laravel::test]
async fn only_people_who_cannot_be_reached_are_unsubscribed(_app: Application) -> laravel::Result<()> {
    for (unsubscribe, code, subscribed) in [
        (true, UNDELIVERABLE, false),
        (true, 131_042, true),
        (true, TOO_MANY, true),
        (false, UNDELIVERABLE, true),
    ] {
        let Sent {
            contact,
            message,
            mut campaign,
            ..
        } = Sent::create(vec![]).await?;
        update!(campaign {
            unsubscribe_unreachable: unsubscribe
        })
        .await?;
        fail(&message, code).await?;

        assert_eq!(
            Contact::find_or_fail(contact.id).await?.subscribed,
            subscribed,
            "{code}"
        );
    }

    Ok(())
}

#[laravel::test]
async fn a_summary_is_sent_once_the_chosen_hours_after_sending(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let _queue = queue::fake().except::<QueueBroadcast>();
    let Sent {
        company,
        message,
        mut campaign,
        ..
    } = Sent::create(vec![1]).await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let former = User::factory().create().await?;
    update!(campaign {
        user_id: user.id,
        summary_after_hours: 3
    })
    .await?;
    let theirs = Sent::create(vec![]).await?;
    let mut other = theirs.campaign;
    update!(other {
        user_id: former.id,
        summary_after_hours: 3
    })
    .await?;

    // A message that waits for a retry isn't finished...
    fail(&message, TOO_MANY).await?;
    send_due().await?;
    app.travel(4.hours());
    send_due().await?;
    mail.assert_nothing_sent();

    retry_due().await?;
    let sent = resent(&message, "wamid.second").await?;
    report(&sent, json!({ "status": "read" })).await?;
    send_due().await?;
    app.travel(2.hours());
    send_due().await?;
    app.travel(61.minutes());
    let (first, second) = tokio::join!(send_due(), send_due());
    first?;
    second?;
    app.travel(1.day());
    send_due().await?;

    mail.assert_queued_times::<BroadcastSummary>(1);
    mail.assert_queued_where::<BroadcastSummary>(|queued| {
        let summary = queued.mailable();

        queued.has_to(&user.email)
            && (summary.recipients, summary.read, summary.failed) == (1, 1, 0)
            && queued
                .html()
                .unwrap_or_default()
                .contains(&format!("/{}/campaigns/{}", company.slug, campaign.id))
    });

    Ok(())
}

#[laravel::test]
async fn results_can_be_searched_filtered_and_exported(app: Application) -> laravel::Result<()> {
    let Sent {
        mut company, campaign, ..
    } = Sent::create(vec![]).await?;
    update!(company {
        timezone: "Asia/Kolkata"
    })
    .await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    for (name, phone, status) in [
        ("=HYPERLINK(\"evil\")", "919876543210", MessageStatus::Failed),
        ("Ravi", "919812345678", MessageStatus::Failed),
    ] {
        create!(Message {
            company: &company,
            contact: create!(Contact {
                company: &company,
                name: name,
                phone: phone
            })
            .await?,
            campaign: &campaign,
            direction: Direction::Outbound,
            body: "Hello",
            status: status,
            error: "@risky",
        })
        .await?;
    }
    for _ in 0..25 {
        create!(Message {
            company: &company,
            contact: Contact::factory().recycle(&company),
            campaign: &campaign,
            direction: Direction::Outbound,
            body: "Hello",
            status: MessageStatus::Read,
        })
        .await?;
    }
    // Another company's broadcast has a recipient of the same name...
    let theirs = Sent::create(vec![]).await?;
    update!(Contact::query().filter(Contact::id.eq(theirs.contact.id)) { name: "Ravi" }).await?;
    let uri = format!("/{}/campaigns/{}", company.slug, campaign.id);

    for (query, total, shown) in [
        ("", 28, 25),
        ("?page=2", 28, 3),
        ("?status=failed", 2, 2),
        ("?search=ravi", 1, 1),
        ("?search=%2B91+98765", 1, 1),
        ("?search=ravi&status=read", 0, 0),
    ] {
        app.get(format!("{uri}{query}"))
            .acting_as(&user)
            .await
            .assert_inertia()
            .equals("messages.total", total)
            .equals("counts.failed", 2)
            .has_count("messages.data", shown);
    }

    let response = app.get(format!("{uri}/export?status=failed")).acting_as(&user).await;
    response.assert_ok();
    let csv = response.text();
    let rows: Vec<&str> = csv.lines().collect();
    assert_eq!(rows.len(), 3, "{csv}");
    assert!(csv.starts_with("\u{feff}name,"));
    assert!(
        csv.contains("'=HYPERLINK") && csv.contains("'@risky") && !csv.contains(",@risky"),
        "{csv}"
    );
    let local = laravel::now().in_tz("Asia/Kolkata")?.format("%Y-%m-%d %H:");
    assert!(rows[1].contains(&local), "{csv}");

    Ok(())
}

/// A broadcast with one message, which WhatsApp accepted.
struct Sent {
    company: Company,
    contact: Contact,
    message: Message,
    campaign: Campaign,
}

impl Sent {
    async fn create(retry_waits: Vec<i32>) -> laravel::Result<Sent> {
        let company = Company::factory().create().await?;
        create!(WhatsAppAccount::factory() { company: &company }).await?;
        let contact = Contact::factory().recycle(&company).create().await?;
        let campaign = create!(Campaign::factory() {
            launched_at: laravel::now(),
            retry_waits: retry_waits,
        })
        .recycle(&company)
        .await?;
        let message = create!(Message {
            company: &company,
            contact: &contact,
            campaign: &campaign,
            message_template_id: campaign.message_template_id,
            template_params: vec!["Asha".to_owned()],
            direction: Direction::Outbound,
            body: "Hello Asha",
            status: MessageStatus::Sent,
            wa_message_id: format!("wamid.{}", campaign.id),
        })
        .await?;

        Ok(Sent {
            company,
            contact,
            message,
            campaign,
        })
    }
}

/// What the send job does when WhatsApp accepts the next attempt.
async fn resent(message: &Message, wa_message_id: &str) -> laravel::Result<Message> {
    let mut message = Message::find_or_fail(message.id).await?;
    assert_eq!(message.status, MessageStatus::Queued);
    update!(message {
        status: MessageStatus::Sent,
        wa_message_id: wa_message_id.to_owned(),
    })
    .await?;

    Ok(message)
}

async fn fail(message: &Message, code: i64) -> laravel::Result<()> {
    let errors = json!([{ "code": code, "title": "Meta's explanation" }]);

    report(message, json!({ "status": "failed", "errors": errors })).await
}

/// Records what Meta's webhook says about the message.
async fn report(message: &Message, mut status: serde_json::Value) -> laravel::Result<()> {
    let account = WhatsAppAccount::of(message.company_id).await?;
    status["id"] = json!(message.wa_message_id);
    let notification: Notification = serde_json::from_value(json!({
        "entry": [{ "id": account.business_account_id, "changes": [{ "field": "messages", "value": {
            "metadata": { "phone_number_id": account.phone_number_id },
            "statuses": [status],
        } }] }]
    }))?;

    webhooks::record(&account, notification).await
}

#[laravel::test]
async fn webhooks_hear_once_about_each_result_and_the_contact_it_changes(_app: Application) -> laravel::Result<()> {
    let _http = client::fake();
    let Sent {
        company,
        contact,
        mut campaign,
        message,
    } = Sent::create(vec![]).await?;
    let tag = Tag::factory().recycle(&company).create().await?;
    update!(campaign {
        delivered_tag_id: tag.id,
        unsubscribe_unreachable: true,
    })
    .await?;
    Webhook::factory().recycle(&company).create().await?;

    report(&message, json!({ "status": "delivered" })).await?;
    fail(&message, UNDELIVERABLE).await?;

    let deliveries = WebhookDelivery::query().order_by(WebhookDelivery::id).get().await?;
    let count = |event| deliveries.iter().filter(|delivery| delivery.event == event).count();
    assert_eq!(count(WebhookEvent::MessageStatus), 2);
    assert_eq!(count(WebhookEvent::ContactUpdated), 2);
    assert!(!Contact::find_or_fail(contact.id).await?.subscribed);

    Ok(())
}
