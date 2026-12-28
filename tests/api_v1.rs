use app::jobs::SendMessage;
use app::models::{
    ApiKey, Company, CompanyStatus, Contact, ContactAttribute, ContactList, Conversation, Direction, MediaFile,
    MediaKind, Message, MessageStatus, MessageTemplate, Role, Tag, User, WhatsAppAccount,
};
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;

/// A company that can send messages, and a key to its API.
async fn company_with_key() -> laravel::Result<(Company, String)> {
    let company = Company::factory().create().await?;
    WhatsAppAccount::factory().recycle(&company).create().await?;
    let token = ApiKey::generate();
    create!(ApiKey {
        company: &company,
        name: "Shop",
        token_hash: ApiKey::hash(&token),
        last_four: &token[token.len() - 4..],
    })
    .await?;

    Ok((company, token))
}

#[laravel::test]
async fn managers_create_keys_that_are_shown_once_and_stored_as_a_hash(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let admin = User::factory().member_of(&company, Role::Admin).create().await?;
    let integrations = format!("/{}/integrations", company.slug);

    app.post(format!("/{}/api-keys", company.slug))
        .acting_as(&admin)
        .json(json!({ "name": "Shop" }))
        .await
        .assert_redirect();

    let key = ApiKey::query().first_or_fail().await?;
    assert_eq!(key.company_id, company.id);
    assert_eq!(key.token_hash.len(), 64);

    let page = app.get(&integrations).acting_as(&admin).await;
    page.assert_ok()
        .assert_dont_see(&key.token_hash)
        .assert_inertia()
        .component("Integrations/Index")
        .has_count("api_keys", 1)
        .equals("api_keys.0.last_four", key.last_four.as_str());

    Ok(())
}

#[laravel::test]
async fn agents_and_other_companies_cannot_manage_keys(app: Application) -> laravel::Result<()> {
    let (company, token) = company_with_key().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let other = Company::factory().create().await?;
    let stranger = User::factory().member_of(&other, Role::Owner).create().await?;
    let key = ApiKey::query().first_or_fail().await?;

    for page in ["integrations", "integrations/api", "triggers", "webhooks"] {
        app.get(format!("/{}/{page}", company.slug))
            .acting_as(&agent)
            .await
            .assert_forbidden();
    }
    app.post(format!("/{}/api-keys", company.slug))
        .acting_as(&agent)
        .json(json!({ "name": "Mine" }))
        .await
        .assert_forbidden();
    // The key isn't one of the stranger's company...
    app.delete(format!("/{}/api-keys/{}", other.slug, key.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();

    app.assert_database_count("api_keys", 1).await;
    app.get("/api/v1/tags").token(&token).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn only_a_valid_key_in_the_header_opens_the_api(app: Application) -> laravel::Result<()> {
    let (company, token) = company_with_key().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;

    app.get("/api/v1/contacts")
        .await
        .assert_unauthorized()
        .assert_header("www-authenticate", "Bearer");
    app.get("/api/v1/contacts")
        .token("key_wrong")
        .await
        .assert_unauthorized();
    for name in ["token", "api_key", "key", "access_token"] {
        app.get(format!("/api/v1/contacts?{name}={token}"))
            .await
            .assert_unauthorized();
    }

    let mut key = ApiKey::query().first_or_fail().await?;
    assert!(key.last_used_at.is_none());
    app.get("/api/v1/contacts").token(&token).await.assert_ok();
    key = ApiKey::find_or_fail(key.id).await?;
    assert!(key.last_used_at.is_some());

    app.delete(format!("/{}/api-keys/{}", company.slug, key.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    app.get("/api/v1/contacts").token(&token).await.assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn suspended_companies_are_refused(app: Application) -> laravel::Result<()> {
    let (mut company, token) = company_with_key().await?;
    update!(company {
        status: CompanyStatus::Suspended
    })
    .await?;

    app.get("/api/v1/contacts").token(&token).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn each_key_has_its_own_rate_limit(app: Application) -> laravel::Result<()> {
    let (_, busy) = company_with_key().await?;
    let (_, quiet) = company_with_key().await?;

    // The limit gives back a request every half second...
    app.freeze_time();
    for _ in 0..120 {
        app.get("/api/v1/tags").token(&busy).await.assert_ok();
    }

    app.get("/api/v1/tags").token(&busy).await.assert_too_many_requests();
    app.get("/api/v1/tags").token(&quiet).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn contacts_can_be_searched_and_filtered(app: Application) -> laravel::Result<()> {
    let (company, token) = company_with_key().await?;
    let asha = create!(Contact::factory() { name: "Asha Rao", phone: "919876543210" })
        .recycle(&company)
        .await?;
    create!(Contact::factory() { name: "Ben", phone: "447700900123", subscribed: false })
        .recycle(&company)
        .await?;
    let list = create!(ContactList {
        company: &company,
        name: "Customers"
    })
    .await?;
    let tag = create!(Tag {
        company: &company,
        name: "vip",
        color: "slate"
    })
    .await?;
    asha.contact_lists().attach_missing(&list).await?;
    asha.tags().attach_missing(&tag).await?;

    app.get("/api/v1/contacts?per_page=1")
        .token(&token)
        .await
        .assert_ok()
        .assert_json_count_at("data", 1)
        .assert_json(json!({ "total": 2 }));

    for query in [
        "search=asha".to_owned(),
        "search=98765".to_owned(),
        "status=subscribed".to_owned(),
        format!("list={}", list.id),
        format!("tag={}", tag.id),
    ] {
        app.get(format!("/api/v1/contacts?{query}"))
            .token(&token)
            .await
            .assert_ok()
            .assert_json_count_at("data", 1)
            .assert_json(json!({ "data": [{
                "id": asha.id,
                "phone": "919876543210",
                "status": "subscribed",
                "lists": [{ "id": list.id, "name": "Customers" }],
                "tags": [{ "id": tag.id, "name": "vip" }],
            }] }));
    }

    for query in ["list=x", "list=999999", "tag=999999", "status=maybe", "per_page=101"] {
        app.get(format!("/api/v1/contacts?{query}"))
            .token(&token)
            .await
            .assert_unprocessable();
    }

    app.get("/api/v1/lists")
        .token(&token)
        .await
        .assert_json_fragment(json!({ "id": list.id, "name": "Customers", "contacts": 1 }));
    app.get("/api/v1/tags")
        .token(&token)
        .await
        .assert_json_fragment(json!({ "id": tag.id, "name": "vip", "contacts": 1 }));

    Ok(())
}

#[laravel::test]
async fn a_key_never_reaches_another_company(app: Application) -> laravel::Result<()> {
    let (company, token) = company_with_key().await?;
    let theirs = Company::factory().create().await?;
    let contact = create!(Contact::factory() { name: "Theirs", phone: "919876543210" })
        .recycle(&theirs)
        .await?;
    let list = create!(ContactList {
        company: &theirs,
        name: "Their list"
    })
    .await?;
    let tag = create!(Tag {
        company: &theirs,
        name: "their-tag",
        color: "slate"
    })
    .await?;
    create!(MessageTemplate::factory().approved() { name: "their_template", body: "Hi" })
        .recycle(&theirs)
        .await?;
    let message = create!(Message {
        company: &theirs,
        contact: &contact,
        direction: Direction::Outbound,
        body: "Secret",
        status: MessageStatus::Sent,
    })
    .await?;

    app.get("/api/v1/contacts")
        .token(&token)
        .await
        .assert_json_count_at("data", 0);
    for uri in ["lists", "tags"] {
        app.get(format!("/api/v1/{uri}"))
            .token(&token)
            .await
            .assert_dont_see("heir");
    }
    app.get(format!("/api/v1/contacts/{}", contact.id))
        .token(&token)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/messages/{}", message.id))
        .token(&token)
        .await
        .assert_not_found();
    for query in [format!("list={}", list.id), format!("tag={}", tag.id)] {
        app.get(format!("/api/v1/contacts?{query}"))
            .token(&token)
            .await
            .assert_unprocessable();
    }
    app.post("/api/v1/messages")
        .token(&token)
        .json(json!({ "to": "919876543210", "template": { "name": "their_template" } }))
        .await
        .assert_unprocessable();

    // The same number and names become records of the key's own company...
    app.post("/api/v1/contacts")
        .token(&token)
        .json(json!({ "phone": "919876543210", "name": "Ours", "lists": ["Their list"], "tags": ["their-tag"] }))
        .await
        .assert_created();
    assert_eq!(Contact::find_or_fail(contact.id).await?.name, "Theirs");
    assert_eq!(contact.contact_lists().count().await?, 0);
    assert_eq!(company.contacts().count().await?, 1);
    assert_eq!(list.contacts().count().await?, 0);
    assert_eq!(tag.contacts().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn contacts_are_added_then_merged_or_replaced_by_phone_number(app: Application) -> laravel::Result<()> {
    let (company, token) = company_with_key().await?;
    let save = async |body: serde_json::Value| app.post("/api/v1/contacts").token(&token).json(body).await;

    save(json!({
        "phone": "+91 98765 43210",
        "first_name": "Asha",
        "last_name": "Rao",
        "email": "ASHA@example.com",
        "lists": ["Customers"],
        "tags": ["vip"],
        "attributes": { "city": "Pune", "orders": 3 },
    }))
    .await
    .assert_created()
    .assert_json(json!({ "data": {
        "phone": "919876543210",
        "name": "Asha Rao",
        "first_name": "Asha",
        "last_name": "Rao",
        "email": "asha@example.com",
        "status": "subscribed",
        "attributes": { "city": "Pune", "orders": "3" },
    } }))
    .assert_json_count_at("data.lists", 1);

    // Merging keeps what the request leaves out...
    save(json!({ "phone": "919876543210", "lists": ["Newsletter"], "tags": ["new"], "attributes": { "orders": null, "plan": "pro" } }))
        .await
        .assert_ok()
        .assert_json_count_at("data.lists", 2)
        .assert_json_count_at("data.tags", 2)
        .assert_json(json!({ "data": {
            "name": "Asha Rao",
            "email": "asha@example.com",
            "attributes": { "city": "Pune", "plan": "pro" },
        } }))
        .assert_json_missing_path("data.attributes.orders");

    // ...and so does replacing, except for the lists, tags and attributes it names.
    save(json!({ "phone": "919876543210", "mode": "replace", "tags": ["gold"], "status": "unsubscribed" }))
        .await
        .assert_ok()
        .assert_json_count_at("data.lists", 2)
        .assert_json_count_at("data.tags", 1)
        .assert_json(json!({ "data": {
            "status": "unsubscribed",
            "tags": [{ "name": "gold" }],
            "attributes": { "city": "Pune", "plan": "pro" },
        } }));

    // A contact is always in some list...
    save(json!({ "phone": "919876543210", "mode": "replace", "lists": [], "attributes": {} }))
        .await
        .assert_ok()
        .assert_json_count_at("data.lists", 1);
    assert_eq!(ContactAttribute::query().count().await?, 0);
    assert_eq!(company.contacts().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn wrong_contact_details_are_explained(app: Application) -> laravel::Result<()> {
    let (_, token) = company_with_key().await?;

    for (body, field) in [
        (json!({ "name": "Asha" }), "phone"),
        (json!({ "phone": "12" }), "phone"),
        (json!({ "phone": "919876543210", "email": "nope" }), "email"),
        (json!({ "phone": "919876543210", "tags": ["x".repeat(51)] }), "tags.0"),
        (
            json!({ "phone": "919876543210", "attributes": { "Bad Name": "x" } }),
            "attributes",
        ),
        (
            json!({ "phone": "919876543210", "attributes": { "city": ["x"] } }),
            "attributes.city",
        ),
    ] {
        app.post("/api/v1/contacts")
            .token(&token)
            .json(body)
            .await
            .assert_unprocessable()
            .assert_see(field);
    }
    app.assert_database_count("contacts", 0).await;

    Ok(())
}

#[laravel::test]
async fn text_goes_out_only_inside_the_reply_window(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let (company, token) = company_with_key().await?;
    let open = create!(Contact::factory() { phone: "919876543210" })
        .recycle(&company)
        .await?;
    create!(Conversation::factory() { contact: &open })
        .recycle(&company)
        .await?;
    let closed = create!(Contact::factory() { phone: "919876543211" })
        .recycle(&company)
        .await?;
    create!(Conversation::factory().expired() { contact: &closed })
        .recycle(&company)
        .await?;

    for phone in ["919876543211", "919876543212"] {
        app.post("/api/v1/messages")
            .token(&token)
            .json(json!({ "to": phone, "text": "Hello" }))
            .await
            .assert_unprocessable();
    }
    queue.assert_nothing_pushed();

    app.post("/api/v1/messages")
        .token(&token)
        .json(json!({ "to": "+91 98765 43210", "text": "Hello" }))
        .await
        .assert_status(202)
        .assert_json(json!({ "data": { "contact_id": open.id, "type": "text", "text": "Hello", "status": "queued" } }));
    queue.assert_pushed_times::<SendMessage>(1);

    let mut message = Message::query().first_or_fail().await?;
    update!(message {
        status: MessageStatus::Delivered,
        wa_message_id: "wamid.1"
    })
    .await?;
    app.get(format!("/api/v1/messages/{}", message.id))
        .token(&token)
        .await
        .assert_ok()
        .assert_json(json!({ "data": { "id": message.id, "status": "delivered", "whatsapp_id": "wamid.1" } }));

    Ok(())
}

#[laravel::test]
async fn approved_templates_reach_anyone_who_did_not_opt_out(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let (mut company, token) = company_with_key().await?;
    update!(company {
        daily_template_limit: 1
    })
    .await?;
    create!(MessageTemplate::factory().approved() { name: "shipped", language: "en", body: "Order {{1}} left." })
        .recycle(&company)
        .await?;
    create!(MessageTemplate::factory() { name: "waiting", body: "Hi" })
        .recycle(&company)
        .await?;
    create!(Contact::factory().unsubscribed() { phone: "919876543299" })
        .recycle(&company)
        .await?;
    let send = async |to: &str, template: serde_json::Value| {
        app.post("/api/v1/messages")
            .token(&token)
            .json(json!({ "to": to, "template": template }))
            .await
    };
    let shipped = json!({ "name": "shipped", "language": "en", "variables": ["1042"] });

    for template in [
        json!({ "name": "waiting" }),
        json!({ "name": "missing" }),
        json!({ "name": "shipped", "language": "fr", "variables": ["1042"] }),
        json!({ "name": "shipped", "variables": [] }),
    ] {
        send("919876543210", template).await.assert_unprocessable();
    }
    send("919876543299", shipped.clone()).await.assert_unprocessable();
    queue.assert_nothing_pushed();

    send("919876543210", shipped.clone())
        .await
        .assert_status(202)
        .assert_json(json!({ "data": { "type": "template", "text": "Order 1042 left.", "status": "queued" } }));
    queue.assert_pushed_times::<SendMessage>(1);

    // The company may send one template a day...
    send("919876543210", shipped).await.assert_too_many_requests();
    app.assert_database_count("messages", 1).await;

    Ok(())
}

#[laravel::test]
async fn a_message_is_either_text_or_a_template_and_needs_whatsapp(app: Application) -> laravel::Result<()> {
    let (company, token) = company_with_key().await?;

    for body in [
        json!({ "to": "919876543210" }),
        json!({ "to": "919876543210", "text": "Hi", "template": { "name": "shipped" } }),
    ] {
        app.post("/api/v1/messages")
            .token(&token)
            .json(body)
            .await
            .assert_unprocessable();
    }

    company.whatsapp_account().delete().await?;
    app.post("/api/v1/messages")
        .token(&token)
        .json(json!({ "to": "919876543210", "text": "Hi" }))
        .await
        .assert_status(409);

    Ok(())
}

#[laravel::test]
async fn templates_use_contact_details_and_their_own_file(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let (company, token) = company_with_key().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let file = MediaFile::factory().recycle(&company).create().await?;
    let buttons = serde_json::from_value(json!([{ "kind": "copy_code", "text": "Copy code", "value": "SAMPLE" }]))?;
    let photo = create!(MessageTemplate::factory().approved() {
        name: "photo", body: "Hi {{1}}", header_media_kind: MediaKind::Image, header_media_id: file.id,
    })
    .recycle(&company)
    .await?;
    create!(MessageTemplate::factory().approved() {
        name: "no_file", body: "Hi", header_media_kind: MediaKind::Image,
    })
    .recycle(&company)
    .await?;
    let code = create!(MessageTemplate::factory().approved() { name: "code", body: "Hi", buttons: Json(buttons) })
        .recycle(&company)
        .await?;
    create!(Contact::factory() { phone: "919876543210", name: "Asha Rao" })
        .recycle(&company)
        .await?;
    let send = async |name: &str, variables: serde_json::Value| {
        app.post("/api/v1/messages")
            .token(&token)
            .json(json!({ "to": "919876543210", "template": { "name": name, "variables": variables } }))
            .await
    };

    send("no_file", json!([])).await.assert_unprocessable();
    send("code", json!([])).await.assert_unprocessable();
    send("photo", json!(["{city}"])).await.assert_unprocessable();
    app.assert_database_count("messages", 0).await;

    send("photo", json!(["{name}"]))
        .await
        .assert_status(202)
        .assert_json(json!({ "data": { "type": "template", "text": "Hi Asha Rao" } }));
    let message = Message::query().first_or_fail().await?;
    assert_eq!(message.template_header_media_id, Some(file.id));

    // Triggered messages have the same limits...
    let save = |template: &MessageTemplate, variables: serde_json::Value| {
        app.post(format!("/{}/triggers", company.slug))
            .acting_as(&user)
            .json(json!({
                "title": "Order", "message_template_id": template.id, "audience": "request",
                "mapping": { "phone": "phone" }, "variables": variables,
            }))
    };
    save(&code, json!([])).await.assert_invalid(&["message_template_id"]);
    save(&photo, json!([{ "path": "name" }])).await.assert_valid(&[]);

    Ok(())
}
