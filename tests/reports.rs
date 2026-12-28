use app::actions::inbox;
use app::actions::webhooks::{self, Notification};
use app::models::{
    AutoReply, AutoReplyRun, ButtonKind, ButtonPress, Campaign, Company, Contact, Direction, Message, MessagePrice,
    MessageSource, MessageStatus, MessageTemplate, Role, TemplateButton, Trigger, TriggerRequest, TriggerRequestStatus,
    User, WhatsAppAccount,
};
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

const REPORTS: [&str; 5] = ["usage", "templates", "broadcasts", "auto-replies", "triggered-messages"];

/// A company in India with its owner, on 15 July 2026 at noon there.
async fn company(app: &Application) -> laravel::Result<(Company, User)> {
    app.travel_to("2026-07-15T06:30:00Z".parse::<Timestamp>()?);
    let company = create!(Company::factory() {
        timezone: "Asia/Kolkata"
    })
    .await?;
    create!(WhatsAppAccount::factory() { company: &company }).await?;
    let user = User::factory().member_of(&company, Role::Owner).create().await?;

    Ok((company, user))
}

async fn contact(company: &Company, phone: &str) -> laravel::Result<Contact> {
    create!(Contact {
        company: company,
        name: "Asha",
        phone: phone
    })
    .await
}

/// Sends the contact a message now, as the send job does.
async fn send(contact: &Contact, template: Option<&MessageTemplate>) -> laravel::Result<Message> {
    let mut message = create!(Message {
        company_id: contact.company_id,
        contact: contact,
        message_template_id: template.map(|template| template.id),
        direction: Direction::Outbound,
        body: "Hello",
        status: MessageStatus::Queued,
    })
    .await?;
    update!(message {
        status: MessageStatus::Sent,
        wa_message_id: format!("wamid.{}", message.id),
    })
    .await?;

    Ok(message)
}

async fn webhook(company: &Company, value: serde_json::Value) -> laravel::Result<()> {
    let account = WhatsAppAccount::of(company.id).await?;
    let mut value = value;
    value["metadata"] = json!({ "phone_number_id": account.phone_number_id });
    let notification: Notification = serde_json::from_value(json!({
        "entry": [{ "id": account.business_account_id, "changes": [{ "field": "messages", "value": value }] }]
    }))?;

    webhooks::record(&account, notification).await
}

/// Records an update from Meta about the message, and returns it afterwards.
async fn report(company: &Company, message: &Message, mut status: serde_json::Value) -> laravel::Result<Message> {
    status["id"] = json!(message.wa_message_id);
    webhook(company, json!({ "statuses": [status] })).await?;

    Message::find_or_fail(message.id).await
}

fn delivered(kind: &str, category: &str) -> serde_json::Value {
    json!({
        "status": "delivered",
        "timestamp": "1784100000",
        "pricing": { "billable": kind == "regular", "pricing_model": "PMP", "type": kind, "category": category },
    })
}

async fn receive(company: &Company, contact: &Contact, text: &str) -> laravel::Result<()> {
    let id = format!("wamid.in.{}", Message::query().count().await?);

    webhook(
        company,
        json!({ "messages": [{ "id": id, "from": contact.phone, "type": "button", "button": { "text": text } }] }),
    )
    .await
}

async fn price(company: &Company, category: &str, calling_code: &str, millionths: i64) -> laravel::Result<()> {
    create!(MessagePrice {
        company: company,
        category: category,
        calling_code: calling_code,
        millionths,
    })
    .await?;

    Ok(())
}

/// The rows of a report's CSV file, with its headings first.
async fn export(app: &Application, company: &Company, user: &User, uri: &str) -> laravel::Result<Vec<Vec<String>>> {
    let response = app
        .get(format!("/{}/reports/{uri}", company.slug))
        .acting_as(user)
        .await;
    response.assert_ok();
    let text = response.text();
    let text = text.strip_prefix('\u{feff}').expect("the file says that it's UTF-8");
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for record in reader.records() {
        rows.push(record?.iter().map(str::to_owned).collect());
    }

    Ok(rows)
}

/// One value of a CSV file, by the first cell of its row and the heading of its column.
fn cell<'a>(rows: &'a [Vec<String>], row: &str, column: &str) -> &'a str {
    let position = rows[0]
        .iter()
        .position(|heading| heading == column)
        .unwrap_or_else(|| panic!("no column {column} in {:?}", rows[0]));
    let row = rows
        .iter()
        .find(|cells| cells[0] == row)
        .unwrap_or_else(|| panic!("no row {row} in {rows:?}"));

    &row[position]
}

#[laravel::test]
async fn only_managers_of_the_company_see_reports(app: Application) -> laravel::Result<()> {
    let (company, owner) = company(&app).await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let other = Company::factory().create().await?;
    let outsider = User::factory().member_of(&other, Role::Owner).create().await?;

    let mut uris: Vec<String> = REPORTS.iter().map(|name| format!("/reports/{name}")).collect();
    uris.extend(["/reports", "/reports/prices", "/reports/usage/by-day/export"].map(str::to_owned));
    for uri in uris {
        let uri = format!("/{}{uri}", company.slug);
        app.get(&uri).acting_as(&owner).await.assert_ok();
        app.get(&uri).acting_as(&agent).await.assert_forbidden();
        app.get(&uri).acting_as(&outsider).await.assert_not_found();
    }
    app.put(format!("/{}/reports/prices", company.slug))
        .acting_as(&agent)
        .json(json!({ "currency": "INR", "prices": [] }))
        .await
        .assert_forbidden();

    for uri in ["/reports/nothing", "/reports/usage/nothing/export"] {
        app.get(format!("/{}{uri}", company.slug))
            .acting_as(&owner)
            .await
            .assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn a_company_never_sees_another_companys_numbers(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (company, user) = company(&app).await?;
    let other = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &other }).await?;
    price(&other, "marketing", "", 1_000_000).await?;

    let template = MessageTemplate::factory().approved().recycle(&other).create().await?;
    let theirs = contact(&other, "919876543210").await?;
    let campaign = create!(Campaign::factory() { launched_at: laravel::now(), message_template: &template })
        .recycle(&other)
        .await?;
    let mut message = send(&theirs, Some(&template)).await?;
    update!(message {
        campaign_id: campaign.id
    })
    .await?;
    report(&other, &message, delivered("regular", "marketing")).await?;
    AutoReply::factory().recycle(&other).create().await?;
    receive(&other, &theirs, "What are your hours?").await?;
    let trigger = Trigger::factory().recycle(&other).create().await?;
    create!(TriggerRequest {
        trigger: &trigger,
        payload: "{}",
        status: TriggerRequestStatus::Rejected
    })
    .await?;

    for name in REPORTS {
        app.get(format!("/{}/reports/{name}", company.slug))
            .acting_as(&user)
            .await
            .assert_inertia()
            .component("Reports/Show")
            .equals("slug", name)
            .equals("name", laravel::config().app.name.as_str())
            .satisfies("report.figures", |figures: Vec<serde_json::Value>| {
                figures.iter().all(|figure| figure["value"] == 0)
            })
            .satisfies("report.tables", |tables: Vec<serde_json::Value>| {
                tables
                    .iter()
                    .filter(|table| !["by-day", "by-source"].contains(&table["key"].as_str().unwrap_or_default()))
                    .all(|table| table["rows"] == json!([]))
            });
    }
    app.get(format!("/{}/reports/prices", company.slug))
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Reports/Prices")
        .has_count("prices", 0);

    Ok(())
}

#[laravel::test]
async fn messages_count_on_the_companys_own_day(app: Application) -> laravel::Result<()> {
    let (company, user) = company(&app).await?;
    let contact = contact(&company, "919876543210").await?;

    // Midnight in India is 18:30 in UTC...
    for moment in ["2026-07-13T18:29:59Z", "2026-07-13T18:30:00Z", "2026-07-14T18:29:59Z"] {
        app.travel_to(moment.parse::<Timestamp>()?);
        send(&contact, None).await?;
    }
    app.travel_to("2026-07-14T18:30:00Z".parse::<Timestamp>()?);

    let rows = export(&app, &company, &user, "usage/by-day/export").await?;
    assert_eq!(rows.len(), 8);
    for (day, sent) in [("2026-07-13", "1"), ("2026-07-14", "2"), ("2026-07-15", "0")] {
        assert_eq!(cell(&rows, day, "Sent"), sent, "{day}");
    }

    let rows = export(&app, &company, &user, "usage/by-day/export?range=today").await?;
    assert_eq!((rows.len(), rows[1][0].as_str()), (2, "2026-07-15"));
    let chosen = "usage/by-day/export?range=custom&from=2026-07-14&to=2026-07-14";
    let rows = export(&app, &company, &user, chosen).await?;
    assert_eq!((rows.len(), cell(&rows, "2026-07-14", "Sent")), (2, "2"));

    Ok(())
}

#[laravel::test]
async fn days_stay_right_when_the_clocks_change(app: Application) -> laravel::Result<()> {
    let (mut company, user) = company(&app).await?;
    update!(company {
        timezone: "America/New_York"
    })
    .await?;
    let contact = contact(&company, "14155550123").await?;

    // 8 March 2026 lasts 23 hours in New York, from 05:00 to 04:00 in UTC...
    for moment in [
        "2026-03-08T04:59:59Z",
        "2026-03-08T05:00:00Z",
        "2026-03-09T03:59:59Z",
        "2026-03-09T04:00:00Z",
    ] {
        app.travel_to(moment.parse::<Timestamp>()?);
        send(&contact, None).await?;
    }

    let rows = export(&app, &company, &user, "usage/by-day/export?range=last_7_days").await?;
    for (day, sent) in [("2026-03-07", "1"), ("2026-03-08", "2"), ("2026-03-09", "1")] {
        assert_eq!(cell(&rows, day, "Sent"), sent, "{day}");
    }

    Ok(())
}

#[laravel::test]
async fn late_and_repeated_updates_keep_their_first_times_and_pricing(app: Application) -> laravel::Result<()> {
    let (company, user) = company(&app).await?;
    let contact = contact(&company, "919876543210").await?;
    let message = send(&contact, None).await?;
    let at = |seconds: i64| Timestamp::from_second(seconds).ok();

    // The read update overtakes the others, and has no pricing in newer versions of Meta's API...
    let read = json!({ "status": "read", "timestamp": "1784100060" });
    let message = report(&company, &message, read.clone()).await?;
    assert_eq!((message.read_at, message.delivered_at), (at(1_784_100_060), None));
    assert_eq!(message.billable, None);

    let message = report(&company, &message, delivered("regular", "authentication-international")).await?;
    assert_eq!(message.status, MessageStatus::Read);
    assert_eq!(message.delivered_at, at(1_784_100_000));
    assert_eq!(message.billable, Some(true));
    assert_eq!(
        message.pricing_category.as_deref(),
        Some("authentication_international")
    );
    assert_eq!(message.pricing_model.as_deref(), Some("PMP"));
    assert_eq!(message.calling_code.as_deref(), Some("91"));

    let mut again = delivered("free_customer_service", "service");
    again["timestamp"] = json!("1784109999");
    report(&company, &message, again).await?;
    let mut read_again = read;
    read_again["timestamp"] = json!("1784109999");
    let repeated = report(&company, &message, read_again).await?;
    assert_eq!(repeated.read_at, message.read_at);
    assert_eq!(repeated.delivered_at, message.delivered_at);
    assert_eq!(repeated.billable, Some(true));
    assert_eq!(repeated.reported_at, message.sent_at);

    let rows = export(&app, &company, &user, "usage/by-source/export").await?;
    for column in ["Sent", "Delivered", "Read", "Paid"] {
        assert_eq!(cell(&rows, "Auto-replies", column), "1", "{column}");
    }

    Ok(())
}

#[laravel::test]
async fn usage_separates_sources_results_and_free_messages(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (company, user) = company(&app).await?;
    let contact = contact(&company, "919876543210").await?;
    let campaign = Campaign::factory().recycle(&company).create().await?;

    let free = send(&contact, None).await?;
    report(&company, &free, delivered("free_customer_service", "service")).await?;
    let mut failed = create!(Message {
        company: &company,
        contact: &contact,
        campaign: &campaign,
        direction: Direction::Outbound,
        body: "Hello",
        status: MessageStatus::Queued,
    })
    .await?;
    update!(failed {
        status: MessageStatus::Failed
    })
    .await?;
    for (user, source) in [(Some(&user), MessageSource::Inbox), (None, MessageSource::AutoReply)] {
        assert_eq!(inbox::send_text(&contact, "Hi", user).await?.source, Some(source));
    }
    let mut api = inbox::send_text(&contact, "Hi", MessageSource::Api).await?;
    update!(api {
        status: MessageStatus::Sent
    })
    .await?;
    receive(&company, &contact, "Thanks").await?;

    let rows = export(&app, &company, &user, "usage/by-source/export").await?;
    for (source, column, count) in [
        ("Auto-replies", "Sent", "1"),
        ("Auto-replies", "Free", "1"),
        ("Auto-replies", "Paid", "0"),
        ("Broadcasts", "Sent", "0"),
        ("Broadcasts", "Failed", "1"),
        ("API", "Sent", "1"),
        ("Inbox", "Sent", "0"),
    ] {
        assert_eq!(cell(&rows, source, column), count, "{source} {column}");
    }
    let rows = export(&app, &company, &user, "usage/by-day/export").await?;
    assert_eq!(cell(&rows, "2026-07-15", "Received"), "1");

    Ok(())
}

#[laravel::test]
async fn a_retried_message_counts_once_on_the_day_it_went_out(app: Application) -> laravel::Result<()> {
    let (company, user) = company(&app).await?;
    let contact = contact(&company, "919876543210").await?;
    let message = send(&contact, None).await?;
    let mut message = report(&company, &message, json!({ "status": "failed" })).await?;
    let rows = export(&app, &company, &user, "usage/by-day/export").await?;
    assert_eq!(cell(&rows, "2026-07-15", "Failed"), "1");

    update!(message {
        status: MessageStatus::Queued
    })
    .await?;
    app.travel(1.day());
    update!(message {
        status: MessageStatus::Sent
    })
    .await?;

    let rows = export(&app, &company, &user, "usage/by-day/export").await?;
    assert_eq!(cell(&rows, "2026-07-15", "Failed"), "0");
    assert_eq!(cell(&rows, "2026-07-16", "Sent"), "1");

    Ok(())
}

#[laravel::test]
async fn costs_are_estimated_from_the_companys_own_prices(app: Application) -> laravel::Result<()> {
    let (mut company, user) = company(&app).await?;
    for (phone, kind, category) in [
        ("919876543210", "regular", "marketing"),
        ("919876543211", "regular", "marketing"),
        ("14155550123", "regular", "marketing"),
        ("919876543212", "free_entry_point", "marketing"),
        ("919876543213", "regular", "utility"),
    ] {
        let message = send(&contact(&company, phone).await?, None).await?;
        report(&company, &message, delivered(kind, category)).await?;
    }
    // Sent, but Meta only charges for what it delivered...
    send(&contact(&company, "919876543214").await?, None).await?;

    let rows = export(&app, &company, &user, "usage/by-day/export").await?;
    assert_eq!(cell(&rows, "2026-07-15", "Paid"), "4");
    assert!(!rows[0].iter().any(|heading| heading.contains("cost")), "{:?}", rows[0]);

    update!(company { currency: "INR" }).await?;
    price(&company, "marketing", "91", 784_600).await?;
    price(&company, "marketing", "", 2_000_000).await?;

    let rows = export(&app, &company, &user, "usage/by-day/export").await?;
    assert_eq!(cell(&rows, "2026-07-15", "Estimated cost (INR)"), "3.5692");
    let rows = export(&app, &company, &user, "usage/by-category/export").await?;
    assert_eq!(cell(&rows, "Utility", "Estimated cost (INR)"), "");
    assert_eq!(cell(&rows, "Utility", "Country code"), "91");
    app.get(format!("/{}/reports/usage", company.slug))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("currency", "INR")
        .satisfies("report.figures", |figures: Vec<serde_json::Value>| {
            figures.iter().any(|figure| {
                figure["label"] == "Estimated cost"
                    && figure["value"] == 3_569_200
                    && figure["note"] == "Without 1 messages that have no price"
            })
        });

    Ok(())
}

#[laravel::test]
async fn managers_replace_their_prices(app: Application) -> laravel::Result<()> {
    let (company, user) = company(&app).await?;
    let other = Company::factory().create().await?;
    price(&other, "marketing", "", 5).await?;
    let uri = format!("/{}/reports/prices", company.slug);
    let save = async |form: serde_json::Value| app.put(&uri).acting_as(&user).json(form).await;
    let row = |category: &str, code: &str, amount: &str| json!({ "category": category, "calling_code": code, "amount": amount });

    save(json!({ "currency": "inr", "prices": [row("marketing", "91", "0.7846"), row("marketing", "", "2")] }))
        .await
        .assert_redirect();
    save(json!({ "currency": "INR", "prices": [row("utility", "", "0.115")] }))
        .await
        .assert_redirect();
    app.get(&uri)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("currency", "INR")
        .equals("prices", json!([row("utility", "", "0.115")]));

    for (form, field) in [
        (
            json!({ "currency": "", "prices": [row("utility", "", "1")] }),
            "currency",
        ),
        (json!({ "currency": "rupees", "prices": [] }), "currency"),
        (
            json!({ "currency": "INR", "prices": [row("gossip", "", "1")] }),
            "prices.0.category",
        ),
        (
            json!({ "currency": "INR", "prices": [row("utility", "", "-1")] }),
            "prices.0.amount",
        ),
        (
            json!({ "currency": "INR", "prices": [row("utility", "", "1"), row("utility", "", "2")] }),
            "prices.1.category",
        ),
    ] {
        save(form).await.assert_invalid(&[field]);
    }
    assert_eq!(company.message_prices().count().await?, 1);
    assert_eq!(other.message_prices().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn templates_show_replies_presses_failures_and_costs(app: Application) -> laravel::Result<()> {
    let (mut company, user) = company(&app).await?;
    update!(company { currency: "INR" }).await?;
    price(&company, "marketing", "", 1_000_000).await?;
    let buttons = ["Yes please", "No thanks"].map(|text| TemplateButton {
        kind: ButtonKind::QuickReply,
        text: text.to_owned(),
        value: None,
        example: None,
    });
    let template = create!(MessageTemplate::factory().approved() { name: "offer", buttons: Json(buttons.to_vec()) })
        .recycle(&company)
        .await?;
    let later = create!(MessageTemplate::factory().approved() { name: "reminder" })
        .recycle(&company)
        .await?;

    let quick = contact(&company, "919876543210").await?;
    let slow = contact(&company, "919876543211").await?;
    let reminded = contact(&company, "919876543212").await?;
    for contact in [&quick, &slow, &reminded] {
        let message = send(contact, Some(&template)).await?;
        report(&company, &message, delivered("regular", "marketing")).await?;
    }
    let unlucky = send(&contact(&company, "919876543213").await?, Some(&template)).await?;
    let errors = json!([{ "code": 131_026, "title": "=Undeliverable" }]);
    report(&company, &unlucky, json!({ "status": "failed", "errors": errors })).await?;

    app.travel(1.hour());
    for text in ["Yes please", "Yes please", "How much is it?"] {
        receive(&company, &quick, text).await?;
    }
    send(&reminded, Some(&later)).await?;
    receive(&company, &reminded, "Fine").await?;
    app.travel(3.days());
    receive(&company, &slow, "Hello?").await?;

    let rows = export(&app, &company, &user, "templates/templates/export?reply_days=2").await?;
    for (column, value) in [
        ("Sent", "3"),
        ("Delivered", "3"),
        ("Delivered %", "100"),
        ("Replies", "1"),
        ("Button presses", "1"),
        ("Failed", "1"),
        ("Estimated cost (INR)", "3.00"),
        ("Estimated cost per delivered (INR)", "1.00"),
    ] {
        assert_eq!(cell(&rows, "offer", column), value, "{column}");
    }
    assert_eq!(cell(&rows, "reminder", "Replies"), "1");
    let rows = export(&app, &company, &user, "templates/templates/export?reply_days=4").await?;
    assert_eq!(cell(&rows, "offer", "Replies"), "2");

    let rows = export(&app, &company, &user, "templates/buttons/export").await?;
    assert_eq!(rows[1], ["offer", "No thanks", "0", "0"]);
    assert_eq!(rows[2], ["offer", "Yes please", "1", "33.3"]);
    assert_eq!(ButtonPress::query().count().await?, 1);
    let rows = export(&app, &company, &user, "templates/failures/export").await?;
    assert_eq!(rows[1], ["offer", "'=Undeliverable", "1"]);

    Ok(())
}

#[laravel::test]
async fn broadcasts_are_compared_by_when_they_started(app: Application) -> laravel::Result<()> {
    let (company, user) = company(&app).await?;
    let asha = contact(&company, "919876543210").await?;
    let ravi = contact(&company, "919876543211").await?;
    for (title, launched_at, contacts) in [
        ("Old", "2026-07-01T06:30:00Z", vec![&ravi]),
        ("Sale", "2026-07-14T06:30:00Z", vec![&asha, &ravi]),
        ("News", "2026-07-15T06:30:00Z", vec![&ravi]),
    ] {
        app.travel_to(launched_at.parse::<Timestamp>()?);
        let campaign = create!(Campaign::factory() { title: title, launched_at: laravel::now() })
            .recycle(&company)
            .await?;
        for contact in contacts {
            let mut message = send(contact, None).await?;
            update!(message {
                campaign_id: campaign.id,
                message_template_id: campaign.message_template_id
            })
            .await?;
        }
        receive(&company, &asha, "Tell me more").await?;
    }

    let rows = export(&app, &company, &user, "broadcasts/broadcasts/export").await?;
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(rows[1][0], "News");
    assert_eq!(cell(&rows, "Sale", "Started"), "2026-07-14 12:00");
    assert_eq!(cell(&rows, "Sale", "Recipients"), "2");
    assert_eq!(cell(&rows, "Sale", "Replies"), "1");
    assert_eq!(cell(&rows, "Sale", "Replies %"), "50");
    assert_eq!(cell(&rows, "News", "Replies"), "0");

    app.get(format!("/{}/reports/broadcasts", company.slug))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("report.charts.0.labels", json!(["News", "Sale"]))
        .equals("report.charts.0.series.2.values", json!([0.0, 50.0]));

    Ok(())
}

#[laravel::test]
async fn auto_replies_show_runs_contacts_and_problems(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (company, user) = company(&app).await?;
    let auto_reply = AutoReply::factory().recycle(&company).create().await?;
    let asha = contact(&company, "919876543210").await?;
    let ravi = contact(&company, "919876543211").await?;

    for contact in [&asha, &asha, &ravi] {
        receive(&company, contact, "What are your hours?").await?;
    }
    let answers = Message::query()
        .filter(Message::direction.eq(Direction::Outbound))
        .order_by(Message::id)
        .get()
        .await?;
    for (mut answer, status) in answers.into_iter().zip([MessageStatus::Read, MessageStatus::Failed]) {
        update!(answer { status: status }).await?;
    }
    create!(AutoReplyRun {
        company_id: company.id,
        auto_reply: &auto_reply,
        contact: &ravi,
        error: "The template of this auto-reply was deleted."
    })
    .await?;

    let rows = export(&app, &company, &user, "auto-replies/auto-replies/export").await?;
    for (column, value) in [
        ("Runs", "4"),
        ("Different contacts", "2"),
        ("Not answered", "1"),
        ("Sent", "1"),
        ("Read", "1"),
        ("Failed", "1"),
    ] {
        assert_eq!(cell(&rows, "hours", column), value, "{column}");
    }
    let rows = export(&app, &company, &user, "auto-replies/failures/export").await?;
    assert_eq!(rows.len(), 3);

    Ok(())
}

#[laravel::test]
async fn triggered_messages_show_requests_and_what_became_of_them(app: Application) -> laravel::Result<()> {
    let (company, user) = company(&app).await?;
    let trigger = create!(Trigger::factory() { title: "Order shipped" })
        .recycle(&company)
        .await?;
    let asha = contact(&company, "919876543210").await?;
    for (status, skipped, error) in [
        (TriggerRequestStatus::Queued, 2, None),
        (TriggerRequestStatus::Rejected, 0, Some("The body isn't JSON.")),
    ] {
        let request = create!(TriggerRequest {
            trigger: &trigger,
            payload: "{}",
            status: status,
            skipped: skipped,
            error: error.map(str::to_owned),
        })
        .await?;
        if status == TriggerRequestStatus::Queued {
            let mut message = create!(Message {
                company: &company,
                contact: &asha,
                trigger_request: &request,
                direction: Direction::Outbound,
                body: "Hello",
                status: MessageStatus::Queued,
            })
            .await?;
            update!(message {
                status: MessageStatus::Sent
            })
            .await?;
            assert_eq!(message.source, Some(MessageSource::Triggered));
        }
    }

    let rows = export(&app, &company, &user, "triggered-messages/triggered-messages/export").await?;
    for (column, value) in [
        ("Requests", "2"),
        ("Rejected requests", "1"),
        ("Skipped people", "2"),
        ("Different contacts", "1"),
        ("Sent", "1"),
    ] {
        assert_eq!(cell(&rows, "Order shipped", column), value, "{column}");
    }
    let rows = export(&app, &company, &user, "triggered-messages/failures/export").await?;
    assert_eq!(
        rows[1],
        ["Order shipped", "Request rejected", "The body isn't JSON.", "1"]
    );

    Ok(())
}
