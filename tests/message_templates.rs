use app::models::{
    ButtonKind, Company, MediaFile, MediaKind, MessageTemplate, Role, TemplateStatus, User, WhatsAppAccount,
};
use laravel::http::{Method, client};
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn new_templates_are_saved_as_drafts(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;

    app.post(format!("/{}/message-templates", company.slug))
        .acting_as(&user)
        .json(json!({
            "name": "diwali_offer",
            "category": "marketing",
            "language": "en_US",
            "body": "Hi {{1}}, enjoy {{2}} off this Diwali!",
            "footer": "Reply STOP to opt out",
            "buttons": [{ "kind": "url", "text": "Shop now", "value": "https://example.com" }],
        }))
        .await
        .assert_redirect();

    let template = MessageTemplate::first_where(MessageTemplate::name.eq("diwali_offer"))
        .await?
        .expect("the template was saved");
    assert_eq!(template.status, TemplateStatus::Draft);
    assert_eq!(template.variable_count(), 2);
    assert_eq!(template.buttons.len(), 1);

    Ok(())
}

#[laravel::test]
async fn template_names_must_follow_metas_rules(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;

    app.post(format!("/{}/message-templates", company.slug))
        .acting_as(&user)
        .json(json!({ "name": "Diwali Offer!", "category": "marketing", "language": "en_US", "body": "Hi" }))
        .await
        .assert_invalid(&["name"]);

    Ok(())
}

#[laravel::test]
async fn drafts_can_be_submitted_to_meta(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &company, phone_number_id: "1001", business_account_id: "2002" })
        .await?;
    let http = client::fake()
        .with(
            "graph.facebook.com/*/2002/message_templates",
            json!({ "id": "987", "status": "PENDING" }),
        )
        .prevent_stray_requests();
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let template = MessageTemplate::factory().recycle(&company).create().await?;

    app.post(format!(
        "/{}/message-templates/{}/submission",
        company.slug, template.id
    ))
    .acting_as(&user)
    .await
    .assert_redirect();

    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.has_header("authorization", "Bearer test-token")
            && request.data()["name"] == template.name.as_str()
            && request.data()["category"] == "MARKETING"
            && request.data()["components"][0]["example"]["body_text"][0][0] == "Sample 1"
    });

    let template = MessageTemplate::find_or_fail(template.id).await?;
    assert_eq!(template.status, TemplateStatus::Pending);
    assert_eq!(template.meta_template_id.as_deref(), Some("987"));

    Ok(())
}

#[laravel::test]
async fn a_rejected_submission_keeps_the_draft(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &company, phone_number_id: "1001", business_account_id: "2002" })
        .await?;
    let _http = client::fake().with(
        "graph.facebook.com/*",
        client::response()
            .status(400)
            .json(json!({ "error": { "message": "Invalid parameter" } })),
    );
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let template = MessageTemplate::factory().recycle(&company).create().await?;

    app.post(format!(
        "/{}/message-templates/{}/submission",
        company.slug, template.id
    ))
    .acting_as(&user)
    .await
    .assert_redirect();

    assert_eq!(
        MessageTemplate::find_or_fail(template.id).await?.status,
        TemplateStatus::Draft
    );

    Ok(())
}

#[laravel::test]
async fn approved_templates_cannot_be_edited(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;

    app.put(format!("/{}/message-templates/{}", company.slug, template.id))
        .acting_as(&user)
        .json(json!({ "name": "changed", "category": "utility", "language": "en_US", "body": "Changed" }))
        .await
        .assert_invalid(&["name"]);

    assert_eq!(MessageTemplate::find_or_fail(template.id).await?.body, template.body);

    Ok(())
}

#[laravel::test]
async fn templates_made_in_meta_can_be_synced(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &company, phone_number_id: "1001", business_account_id: "2002" })
        .await?;
    let _http = client::fake()
        .with(
            "graph.facebook.com/*/2002/message_templates*",
            json!({
                "data": [
                    {
                        "id": "111",
                        "name": "order_update",
                        "language": "en_US",
                        "status": "APPROVED",
                        "category": "UTILITY",
                        "components": [
                            { "type": "HEADER", "format": "TEXT", "text": "Order update" },
                            { "type": "BODY", "text": "Hi {{1}}, your order {{2}} has shipped." },
                            { "type": "FOOTER", "text": "Thanks for shopping" },
                            { "type": "BUTTONS", "buttons": [{ "type": "QUICK_REPLY", "text": "Track" }] },
                        ],
                    },
                    {
                        "id": "222",
                        "name": "welcome_back",
                        "language": "en_US",
                        "status": "REJECTED",
                        "rejected_reason": "PROMOTIONAL",
                        "category": "MARKETING",
                        "components": [{ "type": "BODY", "text": "Welcome back!" }],
                    },
                    {
                        "id": "333",
                        "name": "new_arrivals",
                        "language": "en_US",
                        "status": "APPROVED",
                        "category": "MARKETING",
                        "components": [
                            { "type": "HEADER", "format": "IMAGE" },
                            { "type": "BODY", "text": "See what's new" },
                            { "type": "BUTTONS", "buttons": [
                                { "type": "COPY_CODE", "text": "Copy offer code", "example": ["NEW10"] },
                                { "type": "URL", "text": "Look", "url": "https://example.com/new/{{1}}", "example": ["https://example.com/new/shoes"] },
                            ] },
                        ],
                    },
                    {
                        "id": "444",
                        "name": "named_variables",
                        "language": "en_US",
                        "status": "APPROVED",
                        "category": "MARKETING",
                        "components": [{ "type": "BODY", "text": "Hi {{first_name}}" }],
                    },
                ],
                "paging": { "cursors": { "before": "a", "after": "b" } },
            }),
        )
        .prevent_stray_requests();
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let existing = create!(MessageTemplate::factory() { name: "welcome_back" })
        .recycle(&company)
        .await?;

    app.post(format!("/{}/message-templates/sync", company.slug))
        .acting_as(&user)
        .await
        .assert_redirect_to(format!("/{}/message-templates", company.slug));

    let synced = MessageTemplate::first_where(MessageTemplate::name.eq("order_update"))
        .await?
        .expect("the new template was saved");
    assert_eq!(synced.status, TemplateStatus::Approved);
    assert_eq!(synced.header_text.as_deref(), Some("Order update"));
    assert_eq!(synced.variable_count(), 2);
    assert_eq!(synced.buttons.len(), 1);
    assert_eq!(synced.meta_template_id.as_deref(), Some("111"));

    let existing = MessageTemplate::find_or_fail(existing.id).await?;
    assert_eq!(existing.status, TemplateStatus::Rejected);
    assert_eq!(existing.rejection_reason.as_deref(), Some("PROMOTIONAL"));
    assert_eq!(existing.body, "Welcome back!");

    let with_image = MessageTemplate::first_where(MessageTemplate::name.eq("new_arrivals"))
        .await?
        .expect("templates with a file header are synced too");
    assert_eq!(with_image.header_media_kind, Some(MediaKind::Image));
    assert_eq!(with_image.header_media_id, None);
    assert_eq!(with_image.buttons[0].kind, ButtonKind::CopyCode);
    assert_eq!(with_image.buttons[0].value.as_deref(), Some("NEW10"));
    assert_eq!(
        with_image.buttons[1].value.as_deref(),
        Some("https://example.com/new/{{1}}")
    );
    assert_eq!(with_image.button_value_count(), 2);
    app.assert_database_missing("message_templates", json!({ "name": "named_variables" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn templates_with_a_file_header_upload_its_sample_first(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() {
        company: &company,
        phone_number_id: "1001",
        business_account_id: "2002",
        app_id: "3003",
    })
    .await?;
    let _disk = storage::fake("local")?;
    storage::put("media/photo.png", "the sample").await?;
    let http = client::fake()
        .with("graph.facebook.com/*/3003/uploads", json!({ "id": "upload:abc" }))
        .with("graph.facebook.com/*/upload:abc", json!({ "h": "4::handle" }))
        .with("graph.facebook.com/*/2002/message_templates", json!({ "id": "987" }))
        .prevent_stray_requests();
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let file = MediaFile::factory().recycle(&company).create().await?;

    app.post(format!("/{}/message-templates", company.slug))
        .acting_as(&user)
        .json(json!({
            "name": "diwali_offer",
            "category": "marketing",
            "language": "en_US",
            "header_media_kind": "image",
            "header_media_id": file.id,
            "body": "Enjoy our offer",
            "buttons": [
                { "kind": "quick_reply", "text": "Not now" },
                { "kind": "url", "text": "Shop", "value": "https://example.com/{{1}}", "example": "diwali" },
                { "kind": "copy_code", "text": "Copy code", "value": "DIWALI25" },
            ],
        }))
        .await
        .assert_redirect();
    let template = MessageTemplate::query().first_or_fail().await?;
    app.post(format!(
        "/{}/message-templates/{}/submission",
        company.slug, template.id
    ))
    .acting_as(&user)
    .await
    .assert_redirect();

    http.assert_sent(|request| {
        request.url().ends_with("/upload:abc")
            && request.has_header("authorization", "OAuth test-token")
            && request.has_header("file_offset", "0")
            && request.body() == b"the sample"
    });
    http.assert_sent(|request| {
        let components = &request.data()["components"];

        request.url().ends_with("/message_templates")
            && components[0]
                == json!({ "type": "HEADER", "format": "IMAGE", "example": { "header_handle": ["4::handle"] } })
            && components[2]["buttons"][1]["example"] == json!(["diwali"])
            && components[2]["buttons"][2] == json!({ "type": "COPY_CODE", "example": "DIWALI25" })
    });
    assert_eq!(
        MessageTemplate::find_or_fail(template.id).await?.status,
        TemplateStatus::Pending
    );

    Ok(())
}

#[laravel::test]
async fn template_buttons_follow_metas_limits(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let url = |value: &str| json!({ "kind": "url", "text": "Shop", "value": value, "example": "x" });
    let reply = |text: &str| json!({ "kind": "quick_reply", "text": text });
    let phone = || json!({ "kind": "phone_number", "text": "Call", "value": "+91 98765 43210" });
    let code = |value: &str| json!({ "kind": "copy_code", "text": "Copy code", "value": value });

    for (buttons, field) in [
        (
            json!([url("https://a.com"), url("https://b.com"), url("https://c.com")]),
            "buttons",
        ),
        (json!([phone(), phone()]), "buttons"),
        (json!([code("A"), code("B")]), "buttons"),
        (json!([reply("A"), url("https://a.com"), reply("B")]), "buttons"),
        (json!([url("https://a.com/{{1}}/shoes")]), "buttons.0.value"),
        (json!([url("javascript:alert(1)")]), "buttons.0.value"),
        (
            json!([{ "kind": "url", "text": "Shop", "value": "https://a.com/{{1}}" }]),
            "buttons.0.value",
        ),
        (json!([code("THIS-CODE-IS-MUCH-TOO-LONG")]), "buttons.0.value"),
    ] {
        app.post(format!("/{}/message-templates", company.slug))
            .acting_as(&user)
            .json(
                json!({ "name": "offer", "category": "marketing", "language": "en", "body": "Hi", "buttons": buttons }),
            )
            .await
            .assert_invalid(&[field]);
    }

    app.post(format!("/{}/message-templates", company.slug))
        .acting_as(&user)
        .json(json!({
            "name": "offer", "category": "marketing", "language": "en", "body": "Hi",
            "buttons": [reply("A"), reply("B"), url("https://a.com/{{1}}"), phone(), code("SAVE10")],
        }))
        .await
        .assert_valid(&[]);

    Ok(())
}

#[laravel::test]
async fn a_header_sample_must_be_the_companys_own_file_of_the_right_kind(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let theirs = MediaFile::factory().create().await?;
    let document = MediaFile::factory().document().recycle(&company).create().await?;

    for id in [json!(null), json!(theirs.id), json!(document.id)] {
        app.post(format!("/{}/message-templates", company.slug))
            .acting_as(&user)
            .json(json!({
                "name": "offer", "category": "marketing", "language": "en", "body": "Hi",
                "header_media_kind": "image", "header_media_id": id,
            }))
            .await
            .assert_invalid(&["header_media_id"]);
    }

    Ok(())
}
