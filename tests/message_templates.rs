use app::models::{Company, MessageTemplate, Role, TemplateStatus, User, WhatsAppAccount};
use laravel::http::{Method, client};
use laravel::model::create;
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
                        ],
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

    app.assert_database_missing("message_templates", json!({ "name": "new_arrivals" }))
        .await;

    Ok(())
}
