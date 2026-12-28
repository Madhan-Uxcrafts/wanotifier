use app::actions::assignments::{self, Assignee, CannotAssign};
use app::models::{Company, Conversation, ConversationAssignment, Role, Team, User};
use laravel::model::update;
use laravel::testing::prelude::*;

#[laravel::test]
async fn managers_create_change_and_delete_teams(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let admin = User::factory().member_of(&company, Role::Admin).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let teams = format!("/{}/teams", company.slug);

    app.post(&teams)
        .acting_as(&admin)
        .json(json!({ "name": "Sales", "user_ids": [admin.id, agent.id] }))
        .await
        .assert_redirect_to(&teams);
    let team = Team::query().first_or_fail().await?;
    app.get(&teams)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("Teams/Index")
        .equals("teams.0.name", "Sales")
        .has_count("teams.0.users", 2)
        .has_count("users", 2);

    app.post(&teams)
        .acting_as(&admin)
        .json(json!({ "name": "Sales" }))
        .await
        .assert_invalid(&["name"]);
    app.put(format!("{teams}/{}", team.id))
        .acting_as(&admin)
        .json(json!({ "name": "Sales", "user_ids": [agent.id] }))
        .await
        .assert_redirect_to(&teams);
    assert_eq!(team.users().pluck(User::id).await?, [agent.id]);

    let mut conversation = Conversation::factory().recycle(&company).create().await?;
    let to = Assignee {
        user_id: Some(agent.id),
        team_id: Some(team.id),
    };
    assignments::assign(&mut conversation, to, Some(&admin)).await?;
    app.delete(format!("{teams}/{}", team.id))
        .acting_as(&admin)
        .await
        .assert_redirect_to(&teams);
    app.assert_database_count("teams", 0).await;
    let conversation = Conversation::find_or_fail(conversation.id).await?;
    assert_eq!(
        (conversation.assigned_user_id, conversation.assigned_team_id),
        (Some(agent.id), None)
    );

    Ok(())
}

#[laravel::test]
async fn teams_stay_inside_their_company_and_with_managers(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let other = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let stranger = User::factory().member_of(&other, Role::Owner).create().await?;
    let theirs = Team::factory().recycle(&other).create().await?;
    let teams = format!("/{}/teams", company.slug);
    let form = json!({ "name": "Support", "user_ids": [] });

    app.get(&teams).acting_as(&agent).await.assert_status(403);
    app.post(&teams)
        .acting_as(&agent)
        .json(form.clone())
        .await
        .assert_status(403);
    app.get(&teams).acting_as(&stranger).await.assert_status(404);

    app.put(format!("{teams}/{}", theirs.id))
        .acting_as(&owner)
        .json(form)
        .await
        .assert_status(404);
    app.delete(format!("{teams}/{}", theirs.id))
        .acting_as(&owner)
        .await
        .assert_status(404);
    app.post(&teams)
        .acting_as(&owner)
        .json(json!({ "name": "Support", "user_ids": [stranger.id] }))
        .await
        .assert_invalid(&["user_ids"]);
    app.assert_database_count("teams", 1).await;

    Ok(())
}

#[laravel::test]
async fn every_change_of_who_handles_a_chat_is_recorded(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let team = Team::factory().recycle(&company).create().await?;
    let mut conversation = Conversation::factory().recycle(&company).create().await?;

    assignments::assign(&mut conversation, Assignee::team(team.id), None).await?;
    app.put(format!("/{}/conversations/{}", company.slug, conversation.id))
        .acting_as(&owner)
        .json(json!({ "status": "open", "assigned_user_id": agent.id, "assigned_team_id": team.id }))
        .await
        .assert_redirect();
    // Saving the same again is no change...
    assignments::assign(
        &mut conversation,
        Assignee {
            user_id: Some(agent.id),
            team_id: Some(team.id),
        },
        None,
    )
    .await?;

    app.get(format!("/{}/conversations/{}", company.slug, conversation.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("assignments", 2)
        .equals("assignments.0.automatic", false)
        .equals("assignments.0.user.id", owner.id)
        .equals("assignments.0.from_user", json!(null))
        .equals("assignments.0.to_user.id", agent.id)
        .equals("assignments.1.automatic", true)
        .equals("assignments.1.user", json!(null))
        .equals("assignments.1.to_team.id", team.id);

    Ok(())
}

#[laravel::test]
async fn chats_only_go_to_people_and_teams_of_the_company(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let other = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let stranger = User::factory().member_of(&other, Role::Owner).create().await?;
    let their_team = Team::factory().recycle(&other).create().await?;
    let mut conversation = Conversation::factory().recycle(&company).create().await?;
    let url = format!("/{}/conversations/{}", company.slug, conversation.id);

    app.put(&url)
        .acting_as(&owner)
        .json(json!({ "status": "open", "assigned_user_id": stranger.id }))
        .await
        .assert_invalid(&["assigned_user_id"]);
    app.put(&url)
        .acting_as(&owner)
        .json(json!({ "status": "open", "assigned_team_id": their_team.id }))
        .await
        .assert_invalid(&["assigned_team_id"]);

    let refused = assignments::assign(&mut conversation, Assignee::person(stranger.id), None).await;
    assert_eq!(
        refused.unwrap_err().downcast_ref::<CannotAssign>(),
        Some(&CannotAssign::NotAMember)
    );
    assert_eq!(ConversationAssignment::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn removing_a_member_hands_their_open_chats_to_someone_else(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let other = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let heir = User::factory().member_of(&company, Role::Agent).create().await?;
    let stranger = User::factory().member_of(&other, Role::Agent).create().await?;
    let team = Team::factory().recycle(&company).create().await?;
    team.users().attach(&agent).await?;
    let mut open = Conversation::factory().recycle(&company).create().await?;
    let mut closed = Conversation::factory().recycle(&company).create().await?;
    assignments::assign(&mut open, Assignee::person(agent.id), None).await?;
    assignments::assign(&mut closed, Assignee::person(agent.id), None).await?;
    update!(closed {
        status: app::models::ConversationStatus::Closed
    })
    .await?;
    let member = format!("/{}/members/{}", company.slug, agent.id);

    app.get(format!("/{}/members", company.slug))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .satisfies("members", |members: Vec<serde_json::Value>| {
            members
                .iter()
                .any(|member| member["id"] == agent.id && member["open_chats"] == 1)
        });

    for refused in [stranger.id, agent.id] {
        app.delete(&member)
            .acting_as(&owner)
            .json(json!({ "new_assignee_id": refused }))
            .await
            .assert_invalid(&["new_assignee_id"]);
        assert_eq!(agent.role_in(&company).await?, Some(Role::Agent));
    }

    app.delete(&member)
        .acting_as(&owner)
        .json(json!({ "new_assignee_id": heir.id }))
        .await
        .assert_redirect();

    assert_eq!(agent.role_in(&company).await?, None);
    assert_eq!(team.users().query().count().await?, 0);
    assert_eq!(
        Conversation::find_or_fail(open.id).await?.assigned_user_id,
        Some(heir.id)
    );
    assert_eq!(Conversation::find_or_fail(closed.id).await?.assigned_user_id, None);
    app.assert_database_has(
        "conversation_assignments",
        json!({
            "conversation_id": open.id,
            "user_id": owner.id,
            "from_user_id": agent.id,
            "to_user_id": heir.id,
            "automatic": false,
        }),
    )
    .await;

    Ok(())
}
