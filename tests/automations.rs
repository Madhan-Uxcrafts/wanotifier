use app::actions::automations::send_slow_replies;
use app::actions::{inbox, webhooks};
use app::jobs::SendMessage;
use app::models::{
    AutoReply, Automation, AutomationKind, AutomationRun, Company, CompanyStatus, Contact, Conversation,
    ConversationStatus, Direction, MediaFile, Message, MessageContent, MessageStatus, OfficeHours, OfficeState, Role,
    User, WhatsAppAccount,
};
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

const ASHA: &str = "919876543210";

/// A company in UTC with a WhatsApp number, on Monday 4 January 2027 at noon.
async fn open_company(app: &Application) -> laravel::Result<Company> {
    app.travel_to(at("2027-01-04T12:00:00Z"));
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &company }).await?;

    Ok(company)
}

fn at(time: &str) -> Timestamp {
    time.parse().expect("the test's time is valid")
}

async fn switch_on(company: &Company, kind: AutomationKind) -> laravel::Result<Automation> {
    let mut automation = Automation::of(company.id, kind).await?;
    update!(automation {
        active_since: laravel::now(),
        content: MessageContent::text(format!("{kind:?}")),
    })
    .await?;

    Ok(automation)
}

async fn receive(company: &Company, message: serde_json::Value) -> laravel::Result<()> {
    let account = WhatsAppAccount::of(company.id).await?;
    let mut message = message;
    message["id"] = json!(laravel::str::uuid7().to_string());
    message["from"] = json!(ASHA);
    let notification = json!({ "entry": [{ "id": account.business_account_id, "changes": [{
        "field": "messages",
        "value": { "metadata": { "phone_number_id": account.phone_number_id }, "messages": [message] },
    }] }] });

    webhooks::record(&account, serde_json::from_value(notification)?).await
}

async fn write(company: &Company, body: &str) -> laravel::Result<()> {
    receive(company, json!({ "type": "text", "text": { "body": body } })).await
}

/// What the company sent since the last time this was asked.
async fn sent(company: &Company) -> laravel::Result<Vec<String>> {
    let messages = Message::query()
        .filter(Message::company_id.eq(company.id) & Message::direction.eq(Direction::Outbound))
        .filter(Message::status.eq(MessageStatus::Queued))
        .order_by(Message::id)
        .get()
        .await?;

    let mut bodies = Vec::new();
    for mut message in messages {
        bodies.push(message.body.clone());
        update!(message {
            status: MessageStatus::Sent
        })
        .await?;
    }

    Ok(bodies)
}

async fn asha(company: &Company) -> laravel::Result<Contact> {
    Contact::query()
        .filter(Contact::company_id.eq(company.id) & Contact::phone.eq(ASHA))
        .first_or_fail()
        .await
}

#[laravel::test]
async fn people_are_greeted_once_and_again_after_quiet_days(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = open_company(&app).await?;
    let mut greeting = switch_on(&company, AutomationKind::Greeting).await?;

    receive(&company, json!({ "type": "reaction", "reaction": { "emoji": "x" } })).await?;
    assert!(sent(&company).await?.is_empty());
    receive(
        &company,
        json!({ "type": "location", "location": { "latitude": 1, "longitude": 2 } }),
    )
    .await?;
    assert_eq!(sent(&company).await?, ["Greeting"]);

    app.travel(40.days());
    write(&company, "Hello again").await?;
    assert!(sent(&company).await?.is_empty());

    update!(greeting { quiet_days: 7 }).await?;
    app.travel(6.days());
    write(&company, "Still here").await?;
    assert!(sent(&company).await?.is_empty());
    for _ in 0..2 {
        app.travel((7 * 24 + 1).hours());
        write(&company, "Hi").await?;
        write(&company, "Anyone?").await?;
        assert_eq!(sent(&company).await?, ["Greeting"]);
    }
    assert_eq!(greeting.runs().count().await?, 3);

    Ok(())
}

#[laravel::test]
async fn a_keyword_reply_goes_before_the_other_answers(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = open_company(&app).await?;
    AutoReply::factory().recycle(&company).create().await?;
    switch_on(&company, AutomationKind::Greeting).await?;
    switch_on(&company, AutomationKind::OutOfOffice).await?;

    write(&company, "What are your hours?").await?;
    app.travel_to(at("2027-01-04T20:00:00Z"));
    write(&company, "Your hours?").await?;

    let keyword_reply = "We're open 9am to 6pm, Monday to Saturday.";
    assert_eq!(sent(&company).await?, [keyword_reply, keyword_reply]);
    app.assert_database_count("automation_runs", 0).await;

    Ok(())
}

#[laravel::test]
async fn out_of_office_goes_once_for_each_time_the_company_closes(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let mut company = open_company(&app).await?;
    update!(company {
        timezone: "Asia/Kolkata"
    })
    .await?;
    let mut away = switch_on(&company, AutomationKind::OutOfOffice).await?;
    let hours: OfficeHours = serde_json::from_value(json!({
        "days": [
            [{ "opens_at": "09:00", "closes_at": "13:00" }, { "opens_at": "14:00", "closes_at": "18:00" }],
            [{ "opens_at": "09:00", "closes_at": "18:00" }],
            [{ "opens_at": "09:00", "closes_at": "18:00" }],
            [], [], [], [],
        ],
        "days_off": [{ "date": "2027-01-05", "name": "Holiday" }],
    }))?;
    update!(away { office_hours: hours }).await?;

    // These are local times. India is five and a half hours ahead...
    for (time, answers) in [
        ("2027-01-04T08:59:59+05:30", 1),
        ("2027-01-04T09:00:00+05:30", 0),
        ("2027-01-04T12:59:59+05:30", 0),
        ("2027-01-04T13:00:00+05:30", 1),
        ("2027-01-04T13:59:00+05:30", 0),
        ("2027-01-04T14:00:00+05:30", 0),
        ("2027-01-04T18:00:00+05:30", 1),
        ("2027-01-05T10:00:00+05:30", 0),
        ("2027-01-06T08:00:00+05:30", 0),
        ("2027-01-06T10:00:00+05:30", 0),
        ("2027-01-06T19:00:00+05:30", 1),
        ("2027-01-10T19:00:00+05:30", 0),
    ] {
        app.travel_to(at(time));
        write(&company, "Hello?").await?;
        assert_eq!(sent(&company).await?.len(), answers, "{time}");
    }

    Ok(())
}

#[laravel::test]
async fn nobody_is_greeted_while_out_of_office_answers(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = open_company(&app).await?;
    switch_on(&company, AutomationKind::Greeting).await?;
    let mut away = switch_on(&company, AutomationKind::OutOfOffice).await?;

    app.travel_to(at("2027-01-04T20:00:00Z"));
    write(&company, "Hello").await?;
    write(&company, "Anyone?").await?;
    app.travel_to(at("2027-01-05T10:00:00Z"));
    write(&company, "Good morning").await?;
    assert_eq!(sent(&company).await?, ["OutOfOffice"]);

    asha(&company).await?.delete().await?;
    update!(away {
        active_since: None::<Timestamp>
    })
    .await?;
    app.travel_to(at("2027-01-05T20:00:00Z"));
    write(&company, "Hello").await?;
    assert_eq!(sent(&company).await?, ["Greeting"]);

    Ok(())
}

#[laravel::test]
async fn office_hours_follow_the_clock_of_the_company(_app: Application) -> laravel::Result<()> {
    let night_shift: OfficeHours = serde_json::from_value(json!({
        "days": [
            [{ "opens_at": "22:00", "closes_at": "00:00" }],
            [{ "opens_at": "00:00", "closes_at": "06:00" }],
            [], [], [], [], [{ "opens_at": "08:00", "closes_at": "10:00" }],
        ],
    }))?;
    let state = |time: &str, timezone: &str| night_shift.state_at(at(time), timezone);

    // Hours on both sides of midnight are one stretch...
    assert_eq!(
        state("2027-01-05T02:00:00Z", "UTC")?,
        OfficeState::Open {
            since: at("2027-01-04T22:00:00Z")
        }
    );
    assert_eq!(
        state("2027-01-05T06:00:00Z", "UTC")?,
        OfficeState::Closed {
            since: Some(at("2027-01-05T06:00:00Z"))
        }
    );
    // The clocks in Berlin went forward on Sunday 28 March 2027...
    for (time, opened) in [
        ("2027-03-21T07:30:00Z", "2027-03-21T07:00:00Z"),
        ("2027-03-28T07:30:00Z", "2027-03-28T06:00:00Z"),
    ] {
        assert_eq!(state(time, "Europe/Berlin")?, OfficeState::Open { since: at(opened) });
    }

    let never = OfficeHours {
        days: vec![Vec::new(); 7],
        days_off: Vec::new(),
    };
    assert_eq!(
        never.state_at(at("2027-01-05T02:00:00Z"), "UTC")?,
        OfficeState::Closed { since: None }
    );

    Ok(())
}

#[laravel::test]
async fn a_slow_reply_goes_once_when_only_automatic_answers_were_sent(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = open_company(&app).await?;
    write(&company, "From before it was switched on").await?;
    app.travel(1.minutes());
    switch_on(&company, AutomationKind::SlowReply).await?;
    AutoReply::factory().recycle(&company).create().await?;

    write(&company, "What are your hours?").await?;
    app.travel(20.minutes());
    write(&company, "Hello?").await?;
    app.travel(9.minutes());
    send_slow_replies().await?;
    assert_eq!(sent(&company).await?.len(), 1);

    app.travel(1.minutes());
    send_slow_replies().await?;
    send_slow_replies().await?;
    assert_eq!(sent(&company).await?, ["SlowReply"]);
    let run = AutomationRun::query().first_or_fail().await?;
    assert_eq!(
        Message::find_or_fail(run.incoming_message_id).await?.body,
        "What are your hours?"
    );

    // That covered both messages, but the next one starts another wait...
    app.travel(1.hours());
    send_slow_replies().await?;
    write(&company, "Is anyone there?").await?;
    app.travel(29.minutes());
    send_slow_replies().await?;
    assert!(sent(&company).await?.is_empty());
    app.travel(1.minutes());
    send_slow_replies().await?;
    assert_eq!(sent(&company).await?, ["SlowReply"]);

    Ok(())
}

#[laravel::test]
async fn a_slow_reply_is_not_sent_when_nobody_is_waiting(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let mut company = open_company(&app).await?;
    let mut slow = switch_on(&company, AutomationKind::SlowReply).await?;
    update!(slow {
        during_office_hours: false
    })
    .await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;

    write(&company, "Hello").await?;
    inbox::send_text(&asha(&company).await?, "Hi Asha", Some(&user)).await?;
    app.travel(1.hours());
    send_slow_replies().await?;
    assert_eq!(sent(&company).await?, ["Hi Asha"]);

    write(&company, "Thanks").await?;
    let mut conversation = Conversation::query().first_or_fail().await?;
    update!(conversation {
        status: ConversationStatus::Closed
    })
    .await?;
    app.travel(1.hours());
    send_slow_replies().await?;

    write(&company, "One more thing").await?;
    let mut contact = asha(&company).await?;
    update!(contact { subscribed: false }).await?;
    app.travel(1.hours());
    send_slow_replies().await?;

    update!(contact { subscribed: true }).await?;
    update!(company {
        status: CompanyStatus::Suspended
    })
    .await?;
    send_slow_replies().await?;

    update!(company {
        status: CompanyStatus::Active
    })
    .await?;
    app.travel(24.hours());
    send_slow_replies().await?;
    assert!(sent(&company).await?.is_empty());

    // Everything above is still unanswered, so a new message shows that nothing else was in the way...
    write(&company, "Hello?").await?;
    send_slow_replies().await?;
    assert_eq!(sent(&company).await?, ["SlowReply"]);

    Ok(())
}

#[laravel::test]
async fn during_office_hours_the_wait_starts_at_opening_time(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = open_company(&app).await?;
    switch_on(&company, AutomationKind::SlowReply).await?;

    app.travel_to(at("2027-01-04T17:50:00Z"));
    write(&company, "Hello").await?;
    for time in ["2027-01-04T18:20:00Z", "2027-01-05T08:59:00Z", "2027-01-05T09:29:00Z"] {
        app.travel_to(at(time));
        send_slow_replies().await?;
        assert!(sent(&company).await?.is_empty(), "{time}");
    }
    app.travel_to(at("2027-01-05T09:30:00Z"));
    send_slow_replies().await?;
    assert_eq!(sent(&company).await?, ["SlowReply"]);

    Ok(())
}

#[laravel::test]
async fn todays_words_keep_working_without_any_answer(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = open_company(&app).await?;

    for word in ["STOP", "unsubscribe", " Stop  All "] {
        write(&company, word).await?;
        assert!(!asha(&company).await?.subscribed, "{word}");
        write(&company, "start").await?;
        assert!(asha(&company).await?.subscribed);
    }
    write(&company, "Please stop").await?;
    assert!(asha(&company).await?.subscribed);

    assert!(sent(&company).await?.is_empty());
    let opt_out = Automation::of(company.id, AutomationKind::OptOut).await?;
    assert_eq!(opt_out.runs().count().await?, 3);

    Ok(())
}

#[laravel::test]
async fn the_confirmation_is_the_only_message_after_unsubscribing(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = open_company(&app).await?;
    for kind in AutomationKind::ALL {
        switch_on(&company, kind).await?;
    }
    let mut opt_out = Automation::of(company.id, AutomationKind::OptOut).await?;
    update!(opt_out {
        keywords: Json(vec!["Cancel".to_owned()])
    })
    .await?;

    write(&company, "Hello").await?;
    write(&company, "cancel").await?;
    write(&company, "CANCEL").await?;
    write(&company, "Why do you still write?").await?;
    app.travel(1.hours());
    send_slow_replies().await?;
    app.travel_to(at("2027-01-04T20:00:00Z"));
    write(&company, "Hello?").await?;
    assert_eq!(sent(&company).await?, ["Greeting", "OptOut"]);

    // The confirmation answers the message, so out of office stays silent until the next one...
    write(&company, "START").await?;
    assert_eq!(sent(&company).await?, ["OptIn"]);
    assert!(asha(&company).await?.subscribed);
    write(&company, "Hello?").await?;
    assert_eq!(sent(&company).await?, ["OutOfOffice"]);

    Ok(())
}

#[laravel::test]
async fn a_suspended_company_unsubscribes_people_without_a_word(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let mut company = open_company(&app).await?;
    for kind in AutomationKind::ALL {
        switch_on(&company, kind).await?;
    }
    update!(company {
        status: CompanyStatus::Suspended
    })
    .await?;

    write(&company, "Hello").await?;
    write(&company, "STOP").await?;

    assert!(!asha(&company).await?.subscribed);
    assert!(sent(&company).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn a_message_that_waited_too_long_in_the_queue_is_not_sent(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let company = open_company(&app).await?;
    switch_on(&company, AutomationKind::Greeting).await?;
    switch_on(&company, AutomationKind::OptOut).await?;
    write(&company, "Hello").await?;
    write(&company, "STOP").await?;
    queue.assert_pushed_times::<SendMessage>(2);
    let messages = Message::query()
        .filter(Message::direction.eq(Direction::Outbound))
        .order_by(Message::id)
        .get()
        .await?;

    // The greeting is still in the queue when they opt out, and the confirmation is there for a day...
    app.job(SendMessage {
        message: messages[0].clone(),
    })
    .await
    .assert_succeeded();
    app.travel(25.hours());
    app.job(SendMessage {
        message: messages[1].clone(),
    })
    .await
    .assert_succeeded();

    for (message, reason) in messages.iter().zip(["opted out", "24 hours"]) {
        let message = Message::find_or_fail(message.id).await?;
        assert_eq!(message.status, MessageStatus::Failed);
        assert!(message.error.is_some_and(|error| error.contains(reason)));
    }

    Ok(())
}

#[laravel::test]
async fn managers_edit_automations_and_switch_them(app: Application) -> laravel::Result<()> {
    let company = open_company(&app).await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let greeting = Automation::of(company.id, AutomationKind::Greeting).await?;
    let page = format!("/{}/automations/{}", company.slug, greeting.id);

    app.post(format!("{page}/activation"))
        .acting_as(&user)
        .await
        .assert_redirect_to(format!("{page}/edit"));
    assert!(Automation::find_or_fail(greeting.id).await?.active_since.is_none());

    let save = |input: serde_json::Value| app.put(&page).acting_as(&user).json(input);
    let buttons = json!({ "type": "buttons", "body": "Welcome", "buttons": [{ "title": "Prices" }] });
    save(json!({ "active": true, "content": null }))
        .await
        .assert_invalid(&["content"]);
    save(json!({ "active": true, "content": { "type": "text", "body": " " } }))
        .await
        .assert_invalid(&["content.body"]);
    save(json!({ "active": true, "content": buttons, "quiet_days": 0 }))
        .await
        .assert_invalid(&["quiet_days"]);
    let theirs = MediaFile::factory().create().await?;
    save(json!({ "active": true, "content": { "type": "image", "media_id": theirs.id } }))
        .await
        .assert_invalid(&["content.media_id"]);
    save(json!({ "active": false, "content": buttons, "quiet_days": 30 }))
        .await
        .assert_redirect_to(format!("/{}/automations", company.slug));

    app.post(format!("{page}/activation")).acting_as(&user).await;
    let greeting = Automation::find_or_fail(greeting.id).await?;
    assert_eq!(greeting.quiet_days, Some(30));
    assert!(matches!(
        greeting.active_content(),
        Some(MessageContent::Buttons { .. })
    ));
    app.delete(format!("{page}/activation")).acting_as(&user).await;
    assert!(Automation::find_or_fail(greeting.id).await?.active_content().is_none());

    Ok(())
}

#[laravel::test]
async fn there_is_always_a_word_to_unsubscribe(app: Application) -> laravel::Result<()> {
    let company = open_company(&app).await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let opt_out = Automation::of(company.id, AutomationKind::OptOut).await?;
    let opt_in = Automation::of(company.id, AutomationKind::OptIn).await?;
    let save = |automation: &Automation, keywords: serde_json::Value| {
        app.put(format!("/{}/automations/{}", company.slug, automation.id))
            .acting_as(&user)
            .json(json!({ "keywords": keywords }))
    };

    save(&opt_out, json!([])).await.assert_invalid(&["keywords"]);
    save(&opt_out, json!([" "])).await.assert_invalid(&["keywords.0"]);
    save(&opt_out, json!(["STOP", "start"]))
        .await
        .assert_invalid(&["keywords"]);
    save(&opt_in, json!(["Stop  all"])).await.assert_invalid(&["keywords"]);
    save(&opt_out, json!(["STOP", " बंद ", "stop"])).await.assert_valid(&[]);
    save(&opt_in, json!([])).await.assert_valid(&[]);

    assert_eq!(*Automation::find_or_fail(opt_out.id).await?.keywords, ["STOP", "बंद"]);
    assert!(Automation::find_or_fail(opt_in.id).await?.keywords.is_empty());

    Ok(())
}

#[laravel::test]
async fn office_hours_have_to_make_sense(app: Application) -> laravel::Result<()> {
    let company = open_company(&app).await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let away = Automation::of(company.id, AutomationKind::OutOfOffice).await?;
    let save = |monday: serde_json::Value| {
        app.put(format!("/{}/automations/{}", company.slug, away.id))
            .acting_as(&user)
            .json(json!({ "office_hours": {
                "days": [monday, [], [], [], [], [], []],
                "days_off": [{ "date": "2027-01-26", "name": " " }, { "date": "2027-01-26" }],
            } }))
    };

    save(json!([])).await.assert_invalid(&["office_hours"]);
    for wrong in [
        json!([{ "opens_at": "18:00", "closes_at": "09:00" }]),
        json!([{ "opens_at": "09:00", "closes_at": "13:00" }, { "opens_at": "12:00", "closes_at": "18:00" }]),
    ] {
        save(wrong).await.assert_invalid(&["office_hours.days.0"]);
    }
    save(json!([{ "opens_at": "", "closes_at": "18:00" }]))
        .await
        .assert_invalid(&["office_hours.days.0.0.opens_at"]);
    save(json!([{ "opens_at": "14:00", "closes_at": "00:00" }, { "opens_at": "09:00", "closes_at": "13:00" }]))
        .await
        .assert_valid(&[]);

    let hours = OfficeHours::of(&company).await?;
    assert_eq!(hours.days[0].len(), 2);
    assert!(hours.days[0][0].opens_at < hours.days[0][1].opens_at);
    assert_eq!(hours.days_off.len(), 1);

    Ok(())
}

#[laravel::test]
async fn members_see_runs_but_only_managers_change_automations(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = open_company(&app).await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let greeting = switch_on(&company, AutomationKind::Greeting).await?;
    write(&company, "Hello").await?;
    let page = format!("/{}/automations", company.slug);

    app.get(&page)
        .acting_as(&agent)
        .await
        .assert_inertia()
        .component("Automations/Index")
        .has_count("automations", 5)
        .equals(&format!("run_counts.{}", greeting.id), 1)
        .equals(&format!("contact_counts.{}", greeting.id), 1);
    app.get(format!("{page}/{}", greeting.id))
        .acting_as(&agent)
        .await
        .assert_inertia()
        .has_count("runs.data", 1)
        .equals("runs.data.0.contact.phone", ASHA)
        .equals("runs.data.0.message.body", "Greeting")
        .equals("contacts", 1);

    let page = format!("{page}/{}", greeting.id);
    for request in [
        app.get(format!("{page}/edit")),
        app.put(&page).json(json!({})),
        app.post(format!("{page}/activation")),
        app.delete(format!("{page}/activation")),
    ] {
        request.acting_as(&agent).await.assert_forbidden();
    }
    app.get(&page).await.assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn automations_never_cross_companies(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = open_company(&app).await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let theirs = open_company(&app).await?;
    for kind in AutomationKind::ALL {
        switch_on(&theirs, kind).await?;
    }
    let mut their_words = Automation::of(theirs.id, AutomationKind::OptOut).await?;
    update!(their_words {
        keywords: Json(vec!["Hello".to_owned()])
    })
    .await?;
    write(&theirs, "Hi").await?;

    // The same person writes to a company that has everything switched off...
    write(&company, "Hello").await?;
    app.travel(1.hours());
    send_slow_replies().await?;
    assert!(sent(&company).await?.is_empty());
    assert_eq!(sent(&theirs).await?, ["Greeting", "SlowReply"]);
    assert!(asha(&company).await?.subscribed);

    for (theirs_id, uri) in [(their_words.id, ""), (their_words.id, "/edit")] {
        app.get(format!("/{}/automations/{theirs_id}{uri}", company.slug))
            .acting_as(&owner)
            .await
            .assert_not_found();
    }
    let page = format!("/{}/automations/{}", company.slug, their_words.id);
    for request in [
        app.put(&page).json(json!({ "keywords": ["Changed"] })),
        app.post(format!("{page}/activation")),
        app.delete(format!("{page}/activation")),
    ] {
        request.acting_as(&owner).await.assert_not_found();
    }
    app.get(format!("/{}/automations", company.slug))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("run_counts", json!({}));

    Ok(())
}
