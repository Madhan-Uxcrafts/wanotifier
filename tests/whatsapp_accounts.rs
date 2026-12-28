use app::jobs::SendMessage;
use app::models::{
    Company, Contact, Direction, Message, MessageStatus, MessageTemplate, Role, TemplateStatus, User, WhatsAppAccount,
};
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;

fn meta_with_number(id: &str) -> client::HttpFake {
    client::fake()
        .with(
            "graph.facebook.com/*/2002/phone_numbers*",
            json!({ "data": [{ "id": id }] }),
        )
        .prevent_stray_requests()
}

fn form() -> serde_json::Value {
    json!({
        "phone_number_id": "1001",
        "business_account_id": "2002",
        "access_token": "new-token",
        "app_secret": "new-secret",
    })
}

#[laravel::test]
async fn an_owner_can_connect_update_and_disconnect_whatsapp(app: Application) -> laravel::Result<()> {
    let http = meta_with_number("1001");
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let uri = format!("/{}/whatsapp-account", company.slug);

    app.get(format!("{uri}/edit"))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("WhatsAppAccount/Edit")
        .equals("account", json!(null))
        .equals("whatsappConnected", false);

    app.put(&uri)
        .acting_as(&owner)
        .json(form())
        .await
        .assert_redirect_to(format!("{uri}/edit"));
    http.assert_sent(|request| request.has_header("authorization", "Bearer new-token"));

    let account = WhatsAppAccount::of(company.id).await?;
    assert_eq!(account.access_token.as_str(), "new-token");
    assert_eq!(account.app_secret.as_str(), "new-secret");
    assert_eq!(account.verify_token.len(), 40);

    app.put(&uri)
        .acting_as(&owner)
        .json(json!({ "phone_number_id": "1001", "business_account_id": "2002", "access_token": "", "app_secret": "newer" }))
        .await
        .assert_redirect();

    let updated = WhatsAppAccount::of(company.id).await?;
    assert_eq!(updated.access_token.as_str(), "new-token");
    assert_eq!(updated.app_secret.as_str(), "newer");
    assert_eq!(updated.verify_token, account.verify_token);

    app.get(format!("{uri}/edit"))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_dont_see("new-token")
        .assert_dont_see("newer")
        .assert_inertia()
        .equals("account.phone_number_id", "1001")
        .equals("whatsappConnected", true);

    app.delete(&uri).acting_as(&owner).await.assert_redirect();
    app.assert_database_count("whatsapp_accounts", 0).await;

    Ok(())
}

#[laravel::test]
async fn both_secrets_are_needed_to_connect(app: Application) -> laravel::Result<()> {
    let _http = meta_with_number("1001");
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;

    for field in ["access_token", "app_secret"] {
        let mut input = form();
        input[field] = json!("  ");

        app.put(format!("/{}/whatsapp-account", company.slug))
            .acting_as(&owner)
            .json(input)
            .await
            .assert_invalid(&[field]);
    }

    Ok(())
}

#[laravel::test]
async fn a_number_must_belong_to_the_company_connecting_it(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let uri = format!("/{}/whatsapp-account", company.slug);

    {
        let _http = meta_with_number("9999");
        app.put(&uri)
            .acting_as(&owner)
            .json(form())
            .await
            .assert_invalid(&["phone_number_id"]);
    }
    {
        let _http = client::fake().with(
            "graph.facebook.com/*",
            client::response()
                .status(401)
                .json(json!({ "error": { "message": "Invalid OAuth access token" } })),
        );
        app.put(&uri)
            .acting_as(&owner)
            .json(form())
            .await
            .assert_invalid(&["access_token"]);
    }

    let _http = meta_with_number("1001");
    create!(WhatsAppAccount::factory() { phone_number_id: "1001" }).await?;
    app.put(&uri)
        .acting_as(&owner)
        .json(form())
        .await
        .assert_invalid(&["phone_number_id"]);

    app.assert_database_count("whatsapp_accounts", 1).await;

    Ok(())
}

#[laravel::test]
async fn only_owners_can_see_or_change_the_connection(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &company }).await?;
    let other = Company::factory().create().await?;
    let uri = format!("/{}/whatsapp-account", company.slug);

    for (user, status) in [
        (User::factory().member_of(&company, Role::Admin).create().await?, 403),
        (User::factory().member_of(&company, Role::Agent).create().await?, 403),
        (User::factory().member_of(&other, Role::Owner).create().await?, 404),
    ] {
        app.get(format!("{uri}/edit"))
            .acting_as(&user)
            .await
            .assert_status(status);
        app.put(&uri).acting_as(&user).json(form()).await.assert_status(status);
        app.delete(&uri).acting_as(&user).await.assert_status(status);
    }

    app.assert_database_count("whatsapp_accounts", 1).await;

    Ok(())
}

#[laravel::test]
async fn each_company_sends_with_its_own_number_and_token(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "graph.facebook.com/*/1001/messages",
            json!({ "messages": [{ "id": "wamid.1001" }] }),
        )
        .with(
            "graph.facebook.com/*/3003/messages",
            json!({ "messages": [{ "id": "wamid.3003" }] }),
        )
        .prevent_stray_requests();

    for (number, token) in [("1001", "acme-token"), ("3003", "globex-token")] {
        let company = Company::factory().create().await?;
        create!(WhatsAppAccount::factory() { company: &company, phone_number_id: number, access_token: token }).await?;
        let message = create!(Message {
            company: &company,
            contact: Contact::factory().recycle(&company),
            direction: Direction::Outbound,
            body: "Hello",
            status: MessageStatus::Queued,
        })
        .await?;

        app.job(SendMessage {
            message: message.clone(),
        })
        .await
        .assert_succeeded();

        let sent = Message::find_or_fail(message.id).await?;
        assert_eq!(sent.wa_message_id, Some(format!("wamid.{number}")));
        http.assert_sent(|request| {
            request.url() == format!("https://graph.facebook.com/v27.0/{number}/messages")
                && request.has_header("authorization", &format!("Bearer {token}"))
        });
    }

    Ok(())
}

#[laravel::test]
async fn messages_fail_when_the_company_has_no_connection(app: Application) -> laravel::Result<()> {
    let _http = client::fake().prevent_stray_requests();
    create!(WhatsAppAccount::factory() { phone_number_id: "1001" }).await?;
    let company = Company::factory().create().await?;
    let message = create!(Message {
        company: &company,
        contact: Contact::factory().recycle(&company),
        direction: Direction::Outbound,
        body: "Hello",
        status: MessageStatus::Queued,
    })
    .await?;

    app.job(SendMessage {
        message: message.clone(),
    })
    .attempt(3)
    .await
    .assert_succeeded();

    let message = Message::find_or_fail(message.id).await?;
    assert_eq!(message.status, MessageStatus::Failed);
    assert!(message.error.unwrap_or_default().contains("hasn't connected WhatsApp"));

    Ok(())
}

#[laravel::test]
async fn templates_from_another_business_account_become_drafts(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let uri = format!("/{}/whatsapp-account", company.slug);
    let _http = client::fake()
        .with(
            "graph.facebook.com/*/2002/phone_numbers*",
            json!({ "data": [{ "id": "1001" }] }),
        )
        .with(
            "graph.facebook.com/*/2002/message_templates*",
            json!({ "data": [
                { "id": "kept", "name": "kept", "language": "en_US", "status": "APPROVED", "category": "MARKETING" },
            ] }),
        )
        .prevent_stray_requests();

    // Changing the account and disconnecting first must both notice...
    for disconnected in [false, true] {
        WhatsAppAccount::query().delete().await?;
        if !disconnected {
            create!(WhatsAppAccount::factory() { company: &company, business_account_id: "9009" }).await?;
        }
        let kept = create!(MessageTemplate::factory().approved() { meta_template_id: "kept" })
            .recycle(&company)
            .await?;
        let gone = create!(MessageTemplate::factory() {
            status: TemplateStatus::Pending,
            meta_template_id: "gone"
        })
        .recycle(&company)
        .await?;
        let elsewhere = create!(MessageTemplate::factory().approved() { meta_template_id: "other" }).await?;

        app.put(&uri).acting_as(&owner).json(form()).await.assert_redirect();

        let gone = MessageTemplate::find_or_fail(gone.id).await?;
        assert_eq!(gone.status, TemplateStatus::Draft);
        assert_eq!(gone.meta_template_id, None);
        for unchanged in [kept, elsewhere] {
            let status = MessageTemplate::find_or_fail(unchanged.id).await?.status;
            assert_eq!(status, TemplateStatus::Approved);
        }
    }

    Ok(())
}
