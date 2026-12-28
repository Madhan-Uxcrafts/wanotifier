use app::jobs::SendMessage;
use app::models::{
    Campaign, Company, Contact, ContactList, Direction, Message, MessageStatus, MessageTemplate, Role, User,
    WhatsAppAccount,
};
use laravel::http::client;
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;

#[laravel::test]
async fn broadcasts_need_an_approved_template(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let draft = MessageTemplate::factory().recycle(&company).create().await?;

    app.post(format!("/{}/campaigns", company.slug))
        .acting_as(&user)
        .json(json!({
            "title": "Diwali",
            "message_template_id": draft.id,
            "body_params": ["{name}"],
            "contact_list_ids": [list.id],
        }))
        .await
        .assert_invalid(&["message_template_id"]);

    Ok(())
}

#[laravel::test]
async fn broadcasts_must_fill_every_template_variable(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;

    app.post(format!("/{}/campaigns", company.slug))
        .acting_as(&user)
        .json(json!({
            "title": "Diwali",
            "message_template_id": template.id,
            "body_params": [],
            "contact_list_ids": [list.id],
        }))
        .await
        .assert_invalid(&["body_params"]);

    Ok(())
}

#[laravel::test]
async fn sending_a_broadcast_queues_one_message_per_subscribed_contact(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let queue = queue::fake();
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let customers = ContactList::factory().recycle(&company).create().await?;
    let vips = ContactList::factory().recycle(&company).create().await?;

    let asha = create!(Contact {
        company: &company,
        name: "Asha",
        phone: "919876543210"
    })
    .await?;
    let ravi = create!(Contact {
        company: &company,
        name: "Ravi",
        phone: "919812345678"
    })
    .await?;
    let opted_out = Contact::factory().unsubscribed().recycle(&company).create().await?;
    customers.contacts().attach([&asha, &ravi, &opted_out]).await?;
    vips.contacts().attach(&asha).await?;

    let campaign = create!(Campaign {
        company: &company,
        title: "Diwali",
        message_template: MessageTemplate::factory().approved().recycle(&company),
        body_params: vec!["{name}".to_owned()],
    })
    .await?;
    campaign.contact_lists().attach([&customers, &vips]).await?;

    app.post(format!("/{}/campaigns/{}/launch", company.slug, campaign.id))
        .acting_as(&user)
        .await
        .assert_redirect_to(format!("/{}/campaigns/{}", company.slug, campaign.id));

    queue.assert_pushed_times::<SendMessage>(2);
    app.assert_database_count("messages", 2).await;
    app.assert_database_has(
        "messages",
        json!({
            "contact_id": asha.id,
            "message_template_id": campaign.message_template_id,
            "body": "Hello Asha, thanks for being with us!",
        }),
    )
    .await;
    assert!(Campaign::find_or_fail(campaign.id).await?.is_launched());

    Ok(())
}

#[laravel::test]
async fn a_broadcast_cannot_be_sent_twice(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let queue = queue::fake();
    let user = User::factory().member_of(&company, Role::Admin).create().await?;
    let list = ContactList::factory().recycle(&company).create().await?;
    list.contacts()
        .attach(&Contact::factory().recycle(&company).create().await?)
        .await?;

    let campaign = create!(Campaign::factory() { launched_at: laravel::now() })
        .recycle(&company)
        .await?;
    campaign.contact_lists().attach(&list).await?;

    app.post(format!("/{}/campaigns/{}/launch", company.slug, campaign.id))
        .acting_as(&user)
        .await
        .assert_redirect();

    queue.assert_nothing_pushed();

    Ok(())
}

#[laravel::test]
async fn the_send_job_delivers_a_broadcast_template_with_its_values(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &company, phone_number_id: "1001", business_account_id: "2002" })
        .await?;
    let http = client::fake()
        .with(
            "graph.facebook.com/*/1001/messages",
            json!({ "messages": [{ "id": "wamid.123" }] }),
        )
        .prevent_stray_requests();

    let contact = create!(Contact {
        company: &company,
        name: "Asha",
        phone: "919876543210"
    })
    .await?;
    let campaign = create!(Campaign::factory() { body_params: vec!["{name}".to_owned()] })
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
        status: MessageStatus::Queued,
    })
    .await?;

    app.job(SendMessage {
        message: message.clone(),
    })
    .await
    .assert_succeeded();

    http.assert_sent(|request| {
        request.data()["to"] == "919876543210"
            && request.data()["template"]["components"][0]["parameters"][0]["text"] == "Asha"
    });

    let message = Message::find_or_fail(message.id).await?;
    assert_eq!(message.status, MessageStatus::Sent);
    assert_eq!(message.wa_message_id.as_deref(), Some("wamid.123"));

    Ok(())
}

#[laravel::test]
async fn the_send_job_records_the_error_on_its_last_attempt(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    create!(WhatsAppAccount::factory() { company: &company, phone_number_id: "1001", business_account_id: "2002" })
        .await?;
    let _http = client::fake().with(
        "graph.facebook.com/*",
        client::response()
            .status(400)
            .json(json!({ "error": { "message": "Recipient phone number not in allowed list" } })),
    );

    let campaign = Campaign::factory().recycle(&company).create().await?;
    let message = create!(Message {
        company: &company,
        contact: Contact::factory().recycle(&company),
        campaign: &campaign,
        direction: Direction::Outbound,
        body: "Hello",
        status: MessageStatus::Queued,
    })
    .await?;

    app.job(SendMessage {
        message: message.clone(),
    })
    .attempt(1)
    .await
    .assert_failed();
    app.job(SendMessage {
        message: message.clone(),
    })
    .attempt(3)
    .await
    .assert_succeeded();

    let message = Message::find_or_fail(message.id).await?;
    assert_eq!(message.status, MessageStatus::Failed);
    assert!(message.error.unwrap_or_default().contains("not in allowed list"));

    Ok(())
}
