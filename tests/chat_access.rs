use app::actions::assignments::{self, Assignee};
use app::models::{
    Automation, AutomationKind, ChatAccess, Company, Contact, Conversation, Direction, MediaFile, Message,
    MessageContent, MessageStatus, MessageTemplate, Role, Sequence, SequenceStep, Team, TemplateValues, User,
};
use laravel::model::{create, update};
use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;

/// A company with a team, and one chat for the agent, one for their team and one for nobody.
struct Office {
    company: Company,
    team: Team,
    agent: User,
    own: Conversation,
    teams: Conversation,
    unassigned: Conversation,
}

async fn office(access: ChatAccess) -> laravel::Result<Office> {
    let company = Company::factory().create().await?;
    let agent = User::factory().agent_with(&company, access).create().await?;
    let team = Team::factory().recycle(&company).create().await?;
    team.users().attach(&agent).await?;
    let mut own = Conversation::factory().recycle(&company).create().await?;
    assignments::assign(&mut own, Assignee::person(agent.id), None).await?;
    let mut teams = Conversation::factory().recycle(&company).create().await?;
    assignments::assign(&mut teams, Assignee::team(team.id), None).await?;
    let unassigned = Conversation::factory().recycle(&company).create().await?;

    Ok(Office {
        company,
        team,
        agent,
        own,
        teams,
        unassigned,
    })
}

#[laravel::test]
async fn members_see_all_chats_their_teams_or_their_own(app: Application) -> laravel::Result<()> {
    for (access, visible) in [
        (ChatAccess::All, [true, true, true]),
        (ChatAccess::Teams, [true, true, false]),
        (ChatAccess::Own, [true, false, false]),
    ] {
        let office = office(access).await?;
        let inbox = format!("/{}/conversations", office.company.slug);
        let count = visible.iter().filter(|visible| **visible).count();

        app.get(&inbox)
            .acting_as(&office.agent)
            .await
            .assert_inertia()
            .has_count("conversations.data", count)
            .equals("counts.open", count);
        for (conversation, visible) in [&office.own, &office.teams, &office.unassigned]
            .into_iter()
            .zip(visible)
        {
            app.get(format!("{inbox}/{}", conversation.id))
                .acting_as(&office.agent)
                .await
                .assert_status(if visible { 200 } else { 404 });
        }
    }

    Ok(())
}

#[laravel::test]
async fn managers_see_every_chat_whatever_their_setting_says(app: Application) -> laravel::Result<()> {
    let office = office(ChatAccess::Own).await?;
    let owner = User::factory().member_of(&office.company, Role::Owner).create().await?;
    let member = format!("/{}/members/{}", office.company.slug, office.agent.id);

    app.put(&member)
        .acting_as(&office.agent)
        .json(json!({ "role": "agent", "chat_access": "all" }))
        .await
        .assert_status(403);
    app.put(&member)
        .acting_as(&owner)
        .json(json!({ "role": "admin" }))
        .await
        .assert_redirect();
    assert_eq!(
        office.agent.chat_access_in(office.company.id).await?,
        Some(ChatAccess::All)
    );

    // Their restriction is still there once they are an agent again...
    app.put(&member)
        .acting_as(&owner)
        .json(json!({ "role": "agent" }))
        .await
        .assert_redirect();
    assert_eq!(
        office.agent.chat_access_in(office.company.id).await?,
        Some(ChatAccess::Own)
    );
    app.put(&member)
        .acting_as(&owner)
        .json(json!({ "role": "agent", "chat_access": "teams" }))
        .await
        .assert_redirect();
    assert_eq!(
        office.agent.chat_access_in(office.company.id).await?,
        Some(ChatAccess::Teams)
    );

    Ok(())
}

#[laravel::test]
async fn a_hidden_chat_cannot_be_answered_taken_or_started_again(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let office = office(ChatAccess::Teams).await?;
    let hidden = &office.unassigned;
    let slug = &office.company.slug;
    let template = MessageTemplate::factory()
        .approved()
        .recycle(&office.company)
        .create()
        .await?;

    app.post(format!("/{slug}/conversations/{}/replies", hidden.id))
        .acting_as(&office.agent)
        .json(json!({ "body": "Hello" }))
        .await
        .assert_status(404);
    app.put(format!("/{slug}/conversations/{}", hidden.id))
        .acting_as(&office.agent)
        .json(json!({ "status": "open", "assigned_user_id": office.agent.id }))
        .await
        .assert_status(404);
    app.post(format!("/{slug}/conversations"))
        .acting_as(&office.agent)
        .json(json!({ "contact_id": hidden.contact_id }))
        .await
        .assert_redirect();
    app.post(format!("/{slug}/contacts/{}/template-messages", hidden.contact_id))
        .acting_as(&office.agent)
        .json(json!({ "message_template_id": template.id, "body_params": ["Asha"] }))
        .await;

    queue.assert_nothing_pushed();
    app.assert_database_count("messages", 0).await;
    assert_eq!(Conversation::find_or_fail(hidden.id).await?.assigned_user_id, None);

    Ok(())
}

#[laravel::test]
async fn a_chat_that_a_restricted_agent_starts_is_theirs(app: Application) -> laravel::Result<()> {
    let office = office(ChatAccess::Own).await?;
    let contact = Contact::factory().recycle(&office.company).create().await?;
    let inbox = format!("/{}/conversations", office.company.slug);

    app.post(&inbox)
        .acting_as(&office.agent)
        .json(json!({ "contact_id": contact.id }))
        .await
        .assert_redirect();
    let conversation = Conversation::query()
        .filter(Conversation::contact_id.eq(contact.id))
        .first_or_fail()
        .await?;
    assert_eq!(conversation.assigned_user_id, Some(office.agent.id));

    // Passing it on hides it from them, so they land in the inbox...
    app.put(format!("{inbox}/{}", conversation.id))
        .acting_as(&office.agent)
        .json(json!({ "status": "open", "assigned_team_id": office.team.id }))
        .await
        .assert_redirect_to(&inbox);

    Ok(())
}

#[laravel::test]
async fn files_from_hidden_chats_stay_hidden(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _queue = queue::fake();
    let office = office(ChatAccess::Own).await?;
    let slug = &office.company.slug;
    let mut files = Vec::new();
    for conversation in [&office.own, &office.unassigned] {
        let file = MediaFile::factory().recycle(&office.company).create().await?;
        storage::put(&file.path, "photo").await?;
        let content = MessageContent::Image {
            media_id: file.id,
            caption: None,
        };
        create!(Message {
            company_id: office.company.id,
            contact_id: conversation.contact_id,
            direction: Direction::Outbound,
            body: "Photo",
            content: content,
            status: MessageStatus::Sent,
        })
        .await?;
        files.push(file);
    }
    let (visible, hidden) = (&files[0], &files[1]);

    app.get(format!("/{slug}/media-files/{}", visible.id))
        .acting_as(&office.agent)
        .await
        .assert_ok();
    app.get(format!("/{slug}/media-files/{}", hidden.id))
        .acting_as(&office.agent)
        .await
        .assert_status(404);

    // Sending it to a chat of their own would show it to them as well...
    app.post(format!("/{slug}/conversations/{}/replies", office.own.id))
        .acting_as(&office.agent)
        .json(json!({ "content": { "type": "image", "media_id": hidden.id } }))
        .await
        .assert_status(404);

    Ok(())
}

#[laravel::test]
async fn nobody_reaches_another_companys_chats(app: Application) -> laravel::Result<()> {
    let ours = office(ChatAccess::All).await?;
    let theirs = office(ChatAccess::All).await?;

    app.get(format!("/{}/conversations/{}", ours.company.slug, theirs.own.id))
        .acting_as(&ours.agent)
        .await
        .assert_status(404);
    app.get(format!("/{}/conversations", theirs.company.slug))
        .acting_as(&ours.agent)
        .await
        .assert_status(404);
    for filter in [
        format!("team={}", theirs.team.id),
        format!("member={}", theirs.agent.id),
    ] {
        app.get(format!("/{}/conversations?view=all&{filter}", ours.company.slug))
            .acting_as(&ours.agent)
            .await
            .assert_inertia()
            .has_count("conversations.data", 0);
    }

    Ok(())
}

#[laravel::test]
async fn bots_in_a_hidden_chat_are_out_of_reach(app: Application) -> laravel::Result<()> {
    let office = office(ChatAccess::Own).await?;
    let takeover = |chat: &Conversation| format!("/{}/conversations/{}/takeover", office.company.slug, chat.id);

    for hidden in [&office.teams, &office.unassigned] {
        app.post(takeover(hidden))
            .acting_as(&office.agent)
            .await
            .assert_status(404);
        app.delete(takeover(hidden))
            .acting_as(&office.agent)
            .await
            .assert_status(404);
        let chat = Conversation::find_or_fail(hidden.id).await?;
        assert_eq!(chat.assigned_user_id, None);
    }
    app.post(takeover(&office.own))
        .acting_as(&office.agent)
        .await
        .assert_redirect();

    Ok(())
}

#[laravel::test]
async fn files_of_automations_and_sequences_are_for_everyone(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let office = office(ChatAccess::Own).await?;
    let mut files = Vec::new();
    for _ in 0..3 {
        let file = MediaFile::factory().recycle(&office.company).create().await?;
        storage::put(&file.path, "photo").await?;
        files.push(file);
    }

    let mut greeting = Automation::of(office.company.id, AutomationKind::Greeting).await?;
    let content = MessageContent::Image {
        media_id: files[0].id,
        caption: None,
    };
    update!(greeting { content: content }).await?;
    let sequence = Sequence::factory().recycle(&office.company).create().await?;
    let values = TemplateValues {
        header_media_id: Some(files[1].id),
        ..TemplateValues::default()
    };
    create!(SequenceStep::factory() { template_values: values })
        .recycle(&office.company)
        .recycle(&sequence)
        .await?;

    for (file, status) in files.iter().zip([200, 200, 404]) {
        app.get(format!("/{}/media-files/{}", office.company.slug, file.id))
            .acting_as(&office.agent)
            .await
            .assert_status(status);
    }

    Ok(())
}
