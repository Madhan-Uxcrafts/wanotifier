use app::jobs::{QueueTriggered, SendMessage};
use app::models::{
    Company, CompanyStatus, Contact, ContactList, MediaFile, MediaKind, Message, MessageStatus, MessageTemplate, Role,
    Trigger, TriggerAudience, TriggerMapping, TriggerRequest, TriggerRequestStatus, TriggerVariable, User,
    WhatsAppAccount,
};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const TOKEN: &str = "a-secret-token";

async fn connected_company() -> laravel::Result<Company> {
    let company = Company::factory().create().await?;
    WhatsAppAccount::factory().recycle(&company).create().await?;

    Ok(company)
}

/// A trigger at `TOKEN` with the default mapping, whose template is "Order {{1}} left.".
async fn trigger(company: &Company) -> laravel::Result<Trigger> {
    let template = create!(MessageTemplate::factory().approved() { body: "Order {{1}} left." })
        .recycle(company)
        .await?;

    create!(Trigger::factory() {
        message_template: &template,
        token: TOKEN,
        token_hash: Trigger::hash(TOKEN),
    })
    .recycle(company)
    .await
}

async fn call(app: &Application, body: serde_json::Value) -> TestResponse {
    app.post(format!("/api/triggers/{TOKEN}")).json(body).await
}

fn variable(path: &str, fallback: &str) -> TriggerVariable {
    TriggerVariable {
        path: Some(path.into()),
        fallback: Some(fallback.into()),
    }
}

#[laravel::test]
async fn a_request_adds_its_recipients_and_queues_the_template(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueTriggered>();
    let company = connected_company().await?;
    let trigger = trigger(&company).await?;
    let known = create!(Contact::factory() { phone: "919876543211", name: "Old name" })
        .recycle(&company)
        .await?;

    call(
        &app,
        json!({
            "recipients": [
                { "phone": "+91 98765 43210", "name": "Asha", "lists": ["Customers"], "tags": ["order"], "variables": ["1042"] },
                { "phone": "919876543211", "name": "Ben" },
            ],
            "variables": ["1043"],
        }),
    )
    .await
    .assert_status(202)
    .assert_json(json!({ "data": { "status": "queued", "queued": 2, "skipped": 0 } }));

    let messages = company.messages().order_by(Message::id).get().await?;
    let bodies: Vec<&str> = messages.iter().map(|message| message.body.as_str()).collect();
    assert_eq!(bodies, ["Order 1042 left.", "Order 1043 left."]);
    queue.assert_pushed_times::<SendMessage>(2);

    let asha = company
        .contacts()
        .filter(Contact::phone.eq("919876543210"))
        .first_or_fail()
        .await?;
    assert_eq!(asha.name, "Asha");
    assert!(
        asha.contact_lists()
            .query()
            .filter(ContactList::name.eq("Customers"))
            .exists()
            .await?
    );
    assert_eq!(asha.tags().count().await?, 1);
    assert_eq!(Contact::find_or_fail(known.id).await?.name, "Ben");
    assert_eq!(trigger.trigger_requests().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn people_who_cannot_get_the_message_are_skipped_with_a_reason(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueTriggered>();
    let company = connected_company().await?;
    trigger(&company).await?;
    create!(Contact::factory().unsubscribed() { phone: "919876543210" })
        .recycle(&company)
        .await?;

    let response = call(
        &app,
        json!({ "recipients": [
            { "phone": "919876543210", "variables": ["1"] },
            { "phone": "12", "variables": ["1"] },
            { "phone": "919876543211", "variables": ["1"] },
            { "phone": "+919876543211", "variables": ["1"] },
            { "phone": "919876543212", "variables": [" "] },
        ] }),
    )
    .await;

    response
        .assert_status(202)
        .assert_json(json!({ "data": { "queued": 1, "skipped": 4 } }))
        .assert_json_path("data.recipients.0.skipped", "This contact is unsubscribed.")
        .assert_json_path("data.recipients.4.skipped", "There is no value for {{1}}.");
    queue.assert_pushed_times::<SendMessage>(1);
    assert!(
        !company
            .contacts()
            .filter(Contact::phone.eq("919876543210"))
            .first_or_fail()
            .await?
            .subscribed
    );

    call(&app, json!({ "recipients": [{ "phone": "919876543210" }] }))
        .await
        .assert_status(200)
        .assert_json(json!({ "data": { "status": "skipped", "queued": 0 } }));

    Ok(())
}

#[laravel::test]
async fn fields_can_be_mapped_from_any_request(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake().except::<QueueTriggered>();
    let company = connected_company().await?;
    let mut trigger = trigger(&company).await?;
    let mapping = TriggerMapping {
        recipients: None,
        phone: Some("customer.phones.0".into()),
        name: Some("customer.name".into()),
        lists: None,
        tags: Some("source".into()),
    };
    update!(trigger {
        mapping,
        variables: vec![variable("order.number", "for {name}")],
    })
    .await?;

    let order = |number: serde_json::Value| {
        json!({
            "customer": { "phones": [919876543210_i64], "name": "Asha" },
            "order": { "number": number },
            "source": "web",
        })
    };
    call(&app, order(json!(1042))).await.assert_status(202);
    call(&app, order(json!(null))).await.assert_status(202);
    call(&app, order(json!("10\n42"))).await.assert_status(202);

    let messages = company.messages().order_by(Message::id).get().await?;
    let bodies: Vec<&str> = messages.iter().map(|message| message.body.as_str()).collect();
    assert_eq!(
        bodies,
        ["Order 1042 left.", "Order for Asha left.", "Order 10 42 left."]
    );
    app.assert_database_has("tags", json!({ "company_id": company.id, "name": "web" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn the_recipients_can_be_a_fixed_contact_or_list(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake().except::<QueueTriggered>();
    let company = connected_company().await?;
    let mut trigger = trigger(&company).await?;
    let list = create!(ContactList {
        company: &company,
        name: "Staff"
    })
    .await?;
    let first = Contact::factory().recycle(&company).create().await?;
    let second = Contact::factory().recycle(&company).create().await?;
    let gone = Contact::factory().unsubscribed().recycle(&company).create().await?;
    list.contacts().attach_missing(&[first.id, second.id, gone.id]).await?;

    update!(trigger {
        audience: TriggerAudience::Contact,
        contact_id: first.id
    })
    .await?;
    call(&app, json!({ "variables": ["1"] }))
        .await
        .assert_status(202)
        .assert_json(json!({ "data": { "queued": 1 } }));

    update!(trigger {
        audience: TriggerAudience::List,
        contact_id: None,
        contact_list_id: list.id
    })
    .await?;
    call(&app, json!({ "variables": ["2"] }))
        .await
        .assert_status(202)
        .assert_json(json!({ "data": { "queued": 2, "skipped": 1 } }));

    list.delete().await?;
    call(&app, json!({ "variables": ["3"] })).await.assert_unprocessable();
    app.assert_database_count("messages", 3).await;

    Ok(())
}

#[laravel::test]
async fn an_idempotency_key_prevents_duplicates(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake().except::<QueueTriggered>();
    let mut company = connected_company().await?;
    update!(company {
        daily_template_limit: 0
    })
    .await?;
    trigger(&company).await?;
    let send = async || {
        app.post(format!("/api/triggers/{TOKEN}"))
            .header("idempotency-key", "order-1042")
            .json(json!({ "recipients": [{ "phone": "919876543210", "variables": ["1042"] }] }))
            .await
    };

    // A refused request doesn't use up its key...
    send().await.assert_too_many_requests();
    update!(company {
        daily_template_limit: 10
    })
    .await?;

    let first = send().await;
    first.assert_status(202).assert_header_missing("idempotent-replayed");
    let second = send().await;
    second.assert_status(202).assert_header("idempotent-replayed", "true");
    assert_eq!(first.json(), second.json());
    app.assert_database_count("messages", 1).await;

    Ok(())
}

#[laravel::test]
async fn requests_that_cannot_be_carried_out_change_nothing_and_are_logged(app: Application) -> laravel::Result<()> {
    let queue = queue::fake().except::<QueueTriggered>();
    let mut company = connected_company().await?;
    update!(company {
        daily_template_limit: 1
    })
    .await?;
    let mut trigger = trigger(&company).await?;
    let two = json!({ "recipients": [{ "phone": "919876543210" }, { "phone": "919876543211" }], "variables": ["1"] });

    call(&app, two.clone()).await.assert_too_many_requests();
    call(&app, json!({})).await.assert_unprocessable();
    call(&app, json!([1])).await.assert_unprocessable();
    let crowd = vec![json!({ "phone": "919876543210" }); 101];
    call(&app, json!({ "recipients": crowd })).await.assert_unprocessable();

    let mut template = MessageTemplate::query().first_or_fail().await?;
    update!(template {
        body: "Order {{1}} left at {{2}}."
    })
    .await?;
    call(&app, two.clone()).await.assert_unprocessable();

    update!(trigger { active: false }).await?;
    call(&app, two).await.assert_status(409);

    queue.assert_nothing_pushed();
    app.assert_database_count("contacts", 0).await;
    app.assert_database_count("messages", 0).await;
    let rejected = trigger
        .trigger_requests()
        .filter(TriggerRequest::status.eq(TriggerRequestStatus::Rejected))
        .count()
        .await?;
    assert_eq!(rejected, 6);

    Ok(())
}

#[laravel::test]
async fn wrong_urls_and_suspended_companies_are_refused(app: Application) -> laravel::Result<()> {
    let mut company = connected_company().await?;
    trigger(&company).await?;

    app.post("/api/triggers/wrong").json(json!({})).await.assert_not_found();

    update!(company {
        status: CompanyStatus::Suspended
    })
    .await?;
    call(&app, json!({})).await.assert_forbidden();
    app.assert_database_count("trigger_requests", 0).await;

    Ok(())
}

#[laravel::test]
async fn nothing_is_accepted_before_whatsapp_is_connected(app: Application) -> laravel::Result<()> {
    trigger(&Company::factory().create().await?).await?;

    call(
        &app,
        json!({ "recipients": [{ "phone": "919876543210", "variables": ["1"] }] }),
    )
    .await
    .assert_status(409);
    app.assert_database_count("contacts", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_delay_holds_the_message_back(app: Application) -> laravel::Result<()> {
    let company = connected_company().await?;
    let mut trigger = trigger(&company).await?;
    update!(trigger { delay_minutes: 30 }).await?;
    let queue = queue::fake().except::<QueueTriggered>();

    call(
        &app,
        json!({ "recipients": [{ "phone": "919876543210", "variables": ["1"] }] }),
    )
    .await
    .assert_status(202);

    queue.assert_pushed_times::<SendMessage>(1);
    let job = queue.pushed::<SendMessage>().remove(0);
    assert!(job.delay() > 29.minutes());

    Ok(())
}

#[laravel::test]
async fn someone_who_opts_out_during_the_delay_gets_nothing(app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let company = connected_company().await?;
    trigger(&company).await?;
    let queue = queue::fake().except::<QueueTriggered>();
    call(
        &app,
        json!({ "recipients": [{ "phone": "919876543210", "variables": ["1"] }] }),
    )
    .await
    .assert_status(202);
    queue.assert_pushed_times::<SendMessage>(1);

    let mut contact = Contact::query().first_or_fail().await?;
    update!(contact { subscribed: false }).await?;
    let message = Message::query().first_or_fail().await?;
    let _ = app
        .job(SendMessage {
            message: message.clone(),
        })
        .await;

    http.assert_nothing_sent();
    assert_eq!(Message::find_or_fail(message.id).await?.status, MessageStatus::Failed);

    Ok(())
}

#[laravel::test]
async fn managers_create_edit_and_delete_notifications(app: Application) -> laravel::Result<()> {
    let company = connected_company().await?;
    let admin = User::factory().member_of(&company, Role::Admin).create().await?;
    let template = create!(MessageTemplate::factory().approved() { body: "Order {{1}} left." })
        .recycle(&company)
        .await?;
    let form = json!({
        "title": "Shipped",
        "message_template_id": template.id,
        "active": true,
        "delay_minutes": 5,
        "audience": "request",
        "mapping": { "recipients": "", "phone": "customer.phone" },
        "variables": [{ "path": "order.number", "fallback": "" }],
        "sample": r#"{ "customer": { "phone": "919876543210" } }"#,
    });

    app.get(format!("/{}/triggers/create", company.slug))
        .acting_as(&admin)
        .await
        .assert_ok();
    app.post(format!("/{}/triggers", company.slug))
        .acting_as(&admin)
        .json(form.clone())
        .await
        .assert_redirect();
    let trigger = Trigger::query().first_or_fail().await?;
    assert_eq!(trigger.mapping.phone.as_deref(), Some("customer.phone"));

    let uri = format!("/{}/triggers/{}", company.slug, trigger.id);
    app.get(&uri)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Triggers/Show")
        .has_count("requests.data", 0);
    app.get(format!("{uri}/edit")).acting_as(&admin).await.assert_ok();
    app.get(format!("/{}/triggers", company.slug))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .has_count("triggers", 1);

    let mut wrong = form.clone();
    for (field, value) in [
        ("variables", json!([])),
        ("variables", json!([{ "path": "", "fallback": "" }])),
        ("mapping", json!({ "phone": "" })),
        ("sample", json!("[1]")),
        ("delay_minutes", json!(10081)),
        ("audience", json!("contact")),
        ("audience", json!("list")),
    ] {
        let before = wrong[field].clone();
        wrong[field] = value;
        app.put(&uri)
            .acting_as(&admin)
            .json(wrong.clone())
            .await
            .assert_unprocessable();
        wrong[field] = before;
    }

    let mut changed = form;
    changed["title"] = json!("Sent out");
    app.put(&uri).acting_as(&admin).json(changed).await.assert_redirect();
    assert_eq!(Trigger::find_or_fail(trigger.id).await?.title, "Sent out");

    app.delete(&uri).acting_as(&admin).await.assert_redirect();
    app.assert_database_count("triggers", 0).await;

    Ok(())
}

#[laravel::test]
async fn replacing_the_url_ends_the_old_one(app: Application) -> laravel::Result<()> {
    let company = connected_company().await?;
    let admin = User::factory().member_of(&company, Role::Admin).create().await?;
    let trigger = trigger(&company).await?;

    app.post(format!("/{}/triggers/{}/token", company.slug, trigger.id))
        .acting_as(&admin)
        .await
        .assert_redirect();

    call(&app, json!({})).await.assert_not_found();
    let token = Trigger::find_or_fail(trigger.id).await?.token;
    app.post(format!("/api/triggers/{}", token.as_str()))
        .json(json!({}))
        .await
        .assert_unprocessable();

    Ok(())
}

#[laravel::test]
async fn a_company_cannot_use_anothers_notifications_or_records(app: Application) -> laravel::Result<()> {
    let theirs = connected_company().await?;
    let trigger = trigger(&theirs).await?;
    let their_list = create!(ContactList {
        company: &theirs,
        name: "Theirs"
    })
    .await?;
    let their_contact = Contact::factory().recycle(&theirs).create().await?;
    let company = connected_company().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let template = create!(MessageTemplate::factory().approved() { body: "Hi" })
        .recycle(&company)
        .await?;

    let uri = format!("/{}/triggers/{}", company.slug, trigger.id);
    app.get(&uri).acting_as(&owner).await.assert_not_found();
    app.delete(&uri).acting_as(&owner).await.assert_not_found();
    app.post(format!("{uri}/token"))
        .acting_as(&owner)
        .await
        .assert_not_found();
    app.get(format!("/{}/triggers", theirs.slug))
        .acting_as(&owner)
        .await
        .assert_not_found();

    for (template_id, audience, extra) in [
        (trigger.message_template_id, "request", json!(null)),
        (Some(template.id), "list", json!(their_list.id)),
        (Some(template.id), "contact", json!(null)),
    ] {
        app.post(format!("/{}/triggers", company.slug))
            .acting_as(&owner)
            .json(json!({
                "title": "Mine",
                "message_template_id": template_id,
                "audience": audience,
                "contact_list_id": extra,
                "contact_phone": their_contact.phone,
            }))
            .await
            .assert_unprocessable();
    }
    app.assert_database_count("triggers", 1).await;

    Ok(())
}

#[laravel::test]
async fn a_template_with_a_file_is_sent_with_the_file_saved_with_it(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let company = connected_company().await?;
    let trigger = trigger(&company).await?;
    let file = MediaFile::factory().recycle(&company).create().await?;
    let mut template = MessageTemplate::find_or_fail(trigger.message_template_id.unwrap_or_default()).await?;
    let request = json!({ "recipients": [{ "phone": "919876543210", "variables": ["1"] }] });

    update!(template {
        header_media_kind: MediaKind::Image
    })
    .await?;
    call(&app, request.clone()).await.assert_unprocessable();

    update!(template {
        header_media_id: file.id
    })
    .await?;
    call(&app, request).await.assert_status(202);
    assert_eq!(
        Message::query().first_or_fail().await?.template_header_media_id,
        Some(file.id)
    );

    Ok(())
}
