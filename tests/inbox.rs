use app::jobs::SendMessage;
use app::models::{
    Company, Contact, Conversation, ConversationStatus, Direction, Message, MessageStatus, MessageTemplate, Role, User,
};
use laravel::http::client;
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;

fn app_with_whatsapp() -> Application {
    app::testing::configure()
        .with_envs([
            ("WHATSAPP_ACCESS_TOKEN", "test-token"),
            ("WHATSAPP_PHONE_NUMBER_ID", "1001"),
        ])
        .create()
}

#[laravel::test]
async fn the_inbox_lists_open_conversations_by_default(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    Conversation::factory().recycle(&company).create().await?;
    create!(Conversation::factory() { status: ConversationStatus::Closed })
        .recycle(&company)
        .await?;

    app.get(format!("/{}/conversations", company.slug))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Inbox/Index")
        .has_count("conversations.data", 1);

    app.get(format!("/{}/conversations?view=closed", company.slug))
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("conversations.data", 1);

    Ok(())
}

#[laravel::test]
async fn opening_a_conversation_marks_it_read(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let conversation = create!(Conversation::factory() { unread: true })
        .recycle(&company)
        .await?;

    app.get(format!("/{}/conversations/{}", company.slug, conversation.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Inbox/Show")
        .equals("can_send_text", true);

    assert!(!Conversation::find_or_fail(conversation.id).await?.unread);

    Ok(())
}

#[laravel::test]
async fn team_members_can_reply_within_24_hours(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let queue = queue::fake();
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let conversation = create!(Conversation::factory() { unread: true })
        .recycle(&company)
        .await?;

    app.post(format!("/{}/conversations/{}/replies", company.slug, conversation.id))
        .acting_as(&user)
        .json(json!({ "body": "  Sure, we deliver on Sundays.  " }))
        .await
        .assert_redirect_to(format!("/{}/conversations/{}", company.slug, conversation.id));

    queue.assert_pushed_times::<SendMessage>(1);
    app.assert_database_has(
        "messages",
        json!({
            "contact_id": conversation.contact_id,
            "user_id": user.id,
            "direction": "outbound",
            "body": "Sure, we deliver on Sundays.",
            "message_template_id": null,
        }),
    )
    .await;
    assert!(!Conversation::find_or_fail(conversation.id).await?.unread);

    Ok(())
}

#[laravel::test]
async fn free_text_is_refused_once_the_24_hour_window_closes(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let queue = queue::fake();
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let conversation = Conversation::factory().expired().recycle(&company).create().await?;

    app.post(format!("/{}/conversations/{}/replies", company.slug, conversation.id))
        .acting_as(&user)
        .json(json!({ "body": "Are you still there?" }))
        .await
        .assert_invalid(&["body"]);

    queue.assert_nothing_pushed();

    Ok(())
}

#[laravel::test]
async fn an_approved_template_restarts_an_expired_conversation(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let queue = queue::fake();
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let conversation = Conversation::factory().expired().recycle(&company).create().await?;
    let template = MessageTemplate::factory().approved().recycle(&company).create().await?;

    app.post(format!("/{}/conversations/{}/replies", company.slug, conversation.id))
        .acting_as(&user)
        .json(json!({ "message_template_id": template.id, "body_params": ["Asha"] }))
        .await
        .assert_redirect();

    queue.assert_pushed_times::<SendMessage>(1);
    app.assert_database_has(
        "messages",
        json!({
            "contact_id": conversation.contact_id,
            "message_template_id": template.id,
            "body": "Hello Asha, thanks for being with us!",
        }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn template_replies_must_be_approved_and_complete(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let conversation = Conversation::factory().recycle(&company).create().await?;
    let draft = MessageTemplate::factory().recycle(&company).create().await?;
    let approved = MessageTemplate::factory().approved().recycle(&company).create().await?;

    app.post(format!("/{}/conversations/{}/replies", company.slug, conversation.id))
        .acting_as(&user)
        .json(json!({ "message_template_id": draft.id, "body_params": ["Asha"] }))
        .await
        .assert_invalid(&["message_template_id"]);

    app.post(format!("/{}/conversations/{}/replies", company.slug, conversation.id))
        .acting_as(&user)
        .json(json!({ "message_template_id": approved.id, "body_params": [] }))
        .await
        .assert_invalid(&["body_params"]);

    Ok(())
}

#[laravel::test]
async fn conversations_can_be_assigned_and_closed(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let conversation = Conversation::factory().recycle(&company).create().await?;

    app.put(format!("/{}/conversations/{}", company.slug, conversation.id))
        .acting_as(&user)
        .json(json!({ "status": "open", "assigned_user_id": user.id }))
        .await
        .assert_redirect_to(format!("/{}/conversations/{}", company.slug, conversation.id));

    app.put(format!("/{}/conversations/{}", company.slug, conversation.id))
        .acting_as(&user)
        .json(json!({ "status": "closed", "assigned_user_id": user.id }))
        .await
        .assert_redirect_to(format!("/{}/conversations", company.slug));

    let conversation = Conversation::find_or_fail(conversation.id).await?;
    assert_eq!(conversation.status, ConversationStatus::Closed);
    assert_eq!(conversation.assigned_user_id, Some(user.id));

    Ok(())
}

#[laravel::test]
async fn any_contact_can_be_messaged_from_the_contacts_page(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let contact = Contact::factory().recycle(&company).create().await?;

    for _ in 0..2 {
        app.post(format!("/{}/conversations", company.slug))
            .acting_as(&user)
            .json(json!({ "contact_id": contact.id }))
            .await
            .assert_redirect();
    }

    let conversation = Conversation::first_where(Conversation::contact_id.eq(contact.id))
        .await?
        .expect("a conversation was started");
    assert!(!conversation.can_send_text());
    app.assert_database_count("conversations", 1).await;

    Ok(())
}

#[laravel::test(app = app_with_whatsapp)]
async fn the_send_job_sends_replies_as_plain_text(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let http = client::fake()
        .with(
            "graph.facebook.com/*/1001/messages",
            json!({ "messages": [{ "id": "wamid.456" }] }),
        )
        .prevent_stray_requests();

    let contact = create!(Contact {
        company: &company,
        name: "Asha",
        phone: "919876543210"
    })
    .await?;
    let message = create!(Message {
        company: &company,
        contact: &contact,
        direction: Direction::Outbound,
        body: "Sure, we deliver on Sundays.",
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
            && request.data()["type"] == "text"
            && request.data()["text"]["body"] == "Sure, we deliver on Sundays."
    });
    assert_eq!(
        Message::find_or_fail(message.id).await?.wa_message_id.as_deref(),
        Some("wamid.456")
    );

    Ok(())
}
