use app::actions::inbox;
use app::jobs::MarkAsRead;
use app::models::{
    AutoAssign, Company, Contact, Conversation, ConversationStatus, Direction, InboxSetting, Message, MessageStatus,
    Role, Team, User, WhatsAppAccount,
};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;

/// Somebody new writes, and this is who gets their chat.
async fn next_assignee(company: &Company) -> laravel::Result<Option<u64>> {
    let contact = Contact::factory().recycle(company).create().await?;

    Ok(inbox::receive(&contact).await?.assigned_user_id)
}

async fn assign_to(company: &Company, auto_assign: AutoAssign) -> laravel::Result<InboxSetting> {
    let mut settings = InboxSetting::of(company.id).await?;
    update!(settings {
        auto_assign: auto_assign
    })
    .await?;

    Ok(settings)
}

#[laravel::test]
async fn new_chats_go_to_everyone_in_turn(_app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let stranger = Company::factory().create().await?;
    User::factory().member_of(&stranger, Role::Agent).create().await?;

    assert_eq!(next_assignee(&company).await?, None);

    assign_to(&company, AutoAssign::Everyone).await?;
    for expected in [owner.id, agent.id, owner.id] {
        assert_eq!(next_assignee(&company).await?, Some(expected));
    }

    // Whoever joins later gets their turn, and whoever leaves is skipped...
    let newcomer = User::factory().member_of(&company, Role::Agent).create().await?;
    company.users().detach(&agent).await?;
    for expected in [newcomer.id, owner.id] {
        assert_eq!(next_assignee(&company).await?, Some(expected));
    }

    Ok(())
}

#[laravel::test]
async fn new_chats_can_go_to_agents_chosen_people_or_a_team(_app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let first = User::factory().member_of(&company, Role::Agent).create().await?;
    let second = User::factory().member_of(&company, Role::Agent).create().await?;

    assign_to(&company, AutoAssign::Agents).await?;
    for expected in [first.id, second.id, first.id] {
        assert_eq!(next_assignee(&company).await?, Some(expected));
    }

    let settings = assign_to(&company, AutoAssign::People).await?;
    settings.users().sync(&[owner.id, second.id]).await?;
    for expected in [second.id, owner.id, second.id] {
        assert_eq!(next_assignee(&company).await?, Some(expected));
    }

    let team = Team::factory().recycle(&company).create().await?;
    let mut settings = assign_to(&company, AutoAssign::Team).await?;
    update!(settings {
        auto_assign_team_id: team.id
    })
    .await?;
    // Nobody is in the team, so the chat waits...
    assert_eq!(next_assignee(&company).await?, None);

    team.users().attach(&first).await?;
    let contact = Contact::factory().recycle(&company).create().await?;
    let conversation = inbox::receive(&contact).await?;
    assert_eq!(
        (conversation.assigned_user_id, conversation.assigned_team_id),
        (Some(first.id), Some(team.id))
    );

    Ok(())
}

#[laravel::test]
async fn only_new_and_reopened_chats_move_on(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let first = User::factory().member_of(&company, Role::Agent).create().await?;
    let second = User::factory().member_of(&company, Role::Agent).create().await?;
    assign_to(&company, AutoAssign::Everyone).await?;
    let contact = Contact::factory().recycle(&company).create().await?;

    assert_eq!(inbox::receive(&contact).await?.assigned_user_id, Some(first.id));
    let mut conversation = inbox::receive(&contact).await?;
    assert_eq!(conversation.assigned_user_id, Some(first.id));

    update!(conversation {
        status: ConversationStatus::Closed
    })
    .await?;
    let conversation = inbox::receive(&contact).await?;
    assert!(conversation.is_open());
    assert_eq!(conversation.assigned_user_id, Some(second.id));
    app.assert_database_has(
        "conversation_assignments",
        json!({ "from_user_id": first.id, "to_user_id": second.id, "automatic": true, "user_id": null }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn managers_choose_who_gets_new_chats(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let other = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let stranger = User::factory().member_of(&other, Role::Agent).create().await?;
    let team = Team::factory().recycle(&company).create().await?;
    let their_team = Team::factory().recycle(&other).create().await?;
    let url = format!("/{}/inbox-settings", company.slug);

    for (form, field) in [
        (json!({ "auto_assign": "people" }), "user_ids"),
        (
            json!({ "auto_assign": "people", "user_ids": [stranger.id] }),
            "user_ids",
        ),
        (json!({ "auto_assign": "team" }), "auto_assign_team_id"),
        (
            json!({ "auto_assign": "team", "auto_assign_team_id": their_team.id }),
            "auto_assign_team_id",
        ),
    ] {
        app.put(&url)
            .acting_as(&owner)
            .json(form)
            .await
            .assert_invalid(&[field]);
    }
    app.put(&url)
        .acting_as(&agent)
        .json(json!({ "auto_assign": "everyone" }))
        .await
        .assert_status(403);

    app.put(&url)
        .acting_as(&owner)
        .json(json!({
            "auto_assign": "team",
            "auto_assign_team_id": team.id,
            "user_ids": [agent.id],
            "sends_read_receipts": true,
            "saves_new_contacts": true,
        }))
        .await
        .assert_redirect_to(format!("{url}/edit"));
    app.get(format!("{url}/edit"))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("InboxSettings/Edit")
        .equals("settings.auto_assign", "team")
        .equals("settings.auto_assign_team_id", team.id)
        .equals("settings.sends_read_receipts", true)
        .equals("settings.saves_new_contacts", true)
        .equals("user_ids", json!([agent.id]));

    // New chats would have nowhere to go without the team...
    app.delete(format!("/{}/teams/{}", company.slug, team.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    app.assert_database_has("teams", json!({ "id": team.id })).await;

    Ok(())
}

#[laravel::test]
async fn people_who_write_are_saved_only_when_the_company_wants_it(_app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;

    for saves in [false, true] {
        let mut settings = InboxSetting::of(company.id).await?;
        update!(settings {
            saves_new_contacts: saves
        })
        .await?;
        let contact = create!(Contact::factory() { saved: false }).recycle(&company).await?;
        inbox::receive(&contact).await?;

        assert_eq!(Contact::find_or_fail(contact.id).await?.saved, saves);
        assert_eq!(contact.contact_lists().query().exists().await?, saves);
    }

    Ok(())
}

#[laravel::test]
async fn opening_a_chat_shows_blue_ticks_only_when_the_company_wants_it(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let queue = queue::fake();
    let user = User::factory().member_of(&company, Role::Agent).create().await?;
    let conversation = create!(Conversation::factory() { unread: true })
        .recycle(&company)
        .await?;
    let mut message = None;
    for id in ["wamid.1", "wamid.2"] {
        message = Some(
            create!(Message {
                company_id: company.id,
                contact_id: conversation.contact_id,
                direction: Direction::Inbound,
                body: "Hello",
                status: MessageStatus::Received,
                wa_message_id: id,
            })
            .await?,
        );
    }
    let url = format!("/{}/conversations/{}", company.slug, conversation.id);

    app.get(&url).acting_as(&user).await.assert_ok();
    queue.assert_nothing_pushed();

    let mut settings = InboxSetting::of(company.id).await?;
    update!(settings {
        sends_read_receipts: true
    })
    .await?;
    let mut conversation = Conversation::find_or_fail(conversation.id).await?;
    update!(conversation { unread: true }).await?;
    app.get(&url).acting_as(&user).await.assert_ok();
    app.get(&url).acting_as(&user).await.assert_ok();
    queue.assert_pushed_times::<MarkAsRead>(1);

    let http = client::fake()
        .with("graph.facebook.com/*", json!({ "success": true }))
        .prevent_stray_requests();
    create!(WhatsAppAccount::factory() {
        company: &company,
        phone_number_id: "1001"
    })
    .await?;
    app.job(MarkAsRead {
        message: message.unwrap(),
    })
    .await
    .assert_succeeded();
    http.assert_sent(|request| {
        request.url().ends_with("/1001/messages")
            && request.data()["status"] == "read"
            && request.data()["message_id"] == "wamid.2"
    });

    Ok(())
}
