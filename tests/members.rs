use app::mail::TeamInvitation;
use app::models::{Company, Conversation, Invitation, Role, User};
use laravel::http::Method;
use laravel::mail;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

#[laravel::test]
async fn an_invited_person_creates_an_account_and_joins(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;

    invite(&app, &company, &owner, "Ravi@Example.com", "admin")
        .await
        .assert_redirect_to(format!("/{}/members", company.slug));
    mail.assert_queued_to::<TeamInvitation>("ravi@example.com");
    let link = last_link(&mail);
    let stored = Invitation::query().first_or_fail().await?;
    assert!(!link.contains(&stored.token_hash));

    app.get(&link)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/Invitation")
        .equals("has_account", false);
    app.post(format!("{link}/account"))
        .json(account())
        .await
        .assert_redirect();

    let ravi = User::query()
        .filter(User::email.eq("ravi@example.com"))
        .first_or_fail()
        .await?;
    assert_eq!(ravi.role_in(&company).await?, Some(Role::Admin));
    app.get(format!("/{}", company.slug)).acting_as(&ravi).await.assert_ok();

    // The link works once...
    app.get(&link)
        .await
        .assert_inertia()
        .component("Auth/InvitationExpired");
    app.post(format!("{link}/account"))
        .json(account())
        .await
        .assert_status(404);

    Ok(())
}

#[laravel::test]
async fn someone_with_an_account_signs_in_to_join(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let ravi = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    invite(&app, &company, &owner, &ravi.email, "agent").await;
    let link = last_link(&mail);

    // An account that exists can't be taken over with the invitation...
    app.post(format!("{link}/account")).json(account()).await;
    app.assert_database_count("users", 3).await;
    app.get(format!("{link}/acceptance")).await.assert_redirect_to("/login");

    app.post(format!("{link}/acceptance"))
        .acting_as(&stranger)
        .await
        .assert_status(403);
    assert_eq!(stranger.role_in(&company).await?, None);

    app.post(format!("{link}/acceptance"))
        .acting_as(&ravi)
        .await
        .assert_redirect_to(format!("/{}", company.slug));
    assert_eq!(ravi.role_in(&company).await?, Some(Role::Agent));

    Ok(())
}

#[laravel::test]
async fn old_links_stop_working(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;

    invite(&app, &company, &owner, "ravi@example.com", "agent").await;
    let replaced = last_link(&mail);
    invite(&app, &company, &owner, "ravi@example.com", "agent").await;
    let current = last_link(&mail);
    app.assert_database_count("invitations", 1).await;
    app.post(format!("{replaced}/account"))
        .json(account())
        .await
        .assert_status(404);

    let mut invitation = Invitation::query().first_or_fail().await?;
    update!(invitation {
        expires_at: laravel::now() - 1.minutes()
    })
    .await?;
    app.post(format!("{current}/account"))
        .json(account())
        .await
        .assert_status(404);

    invite(&app, &company, &owner, "ravi@example.com", "agent").await;
    let cancelled = last_link(&mail);
    app.delete(format!("/{}/invitations/{}", company.slug, invitation.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    app.post(format!("{cancelled}/account"))
        .json(account())
        .await
        .assert_status(404);
    app.assert_database_count("users", 1).await;

    Ok(())
}

#[laravel::test]
async fn accepting_twice_never_changes_a_members_role(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let ravi = User::factory().create().await?;
    invite(&app, &company, &owner, &ravi.email, "owner").await;
    company
        .users()
        .attach((
            &ravi,
            laravel::model::joined!(app::models::Membership { role: Role::Agent }),
        ))
        .await?;

    app.post(format!("{}/acceptance", last_link(&mail)))
        .acting_as(&ravi)
        .await
        .assert_redirect();
    assert_eq!(ravi.role_in(&company).await?, Some(Role::Agent));

    invite(&app, &company, &owner, &ravi.email, "admin")
        .await
        .assert_invalid(&["email"]);

    Ok(())
}

#[laravel::test]
async fn admins_cannot_touch_owners_or_make_them(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let admin = User::factory().member_of(&company, Role::Admin).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    invite(&app, &company, &owner, "boss@example.com", "owner").await;
    let invitation = Invitation::query().first_or_fail().await?;

    invite(&app, &company, &admin, "friend@example.com", "owner")
        .await
        .assert_status(403);
    invite(&app, &company, &admin, "boss@example.com", "agent")
        .await
        .assert_status(403);
    mail.assert_queued_times::<TeamInvitation>(1);

    for (method, uri, role) in [
        (Method::PUT, format!("members/{}", owner.id), "agent"),
        (Method::PUT, format!("members/{}", agent.id), "owner"),
        (Method::PUT, format!("members/{}", admin.id), "owner"),
        (Method::DELETE, format!("members/{}", owner.id), ""),
        (Method::DELETE, format!("invitations/{}", invitation.id), ""),
    ] {
        let uri = format!("/{}/{uri}", company.slug);
        let request = match method {
            Method::PUT => app.put(&uri).json(json!({ "role": role })),
            _ => app.delete(&uri),
        };
        let status = request.acting_as(&admin).await.status();

        assert_eq!(status, 403, "{method} {uri} {role}");
    }

    app.put(format!("/{}/members/{}", company.slug, agent.id))
        .acting_as(&admin)
        .json(json!({ "role": "admin" }))
        .await
        .assert_redirect();
    assert_eq!(agent.role_in(&company).await?, Some(Role::Admin));

    Ok(())
}

#[laravel::test]
async fn a_company_always_keeps_an_owner(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let uri = format!("/{}/members/{}", company.slug, owner.id);

    app.put(&uri)
        .acting_as(&owner)
        .json(json!({ "role": "agent" }))
        .await
        .assert_status(403);
    app.delete(&uri).acting_as(&owner).await.assert_status(403);
    assert_eq!(owner.role_in(&company).await?, Some(Role::Owner));

    Ok(())
}

#[laravel::test]
async fn a_removed_member_loses_access_and_their_chats(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let other = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let agent = User::factory()
        .member_of(&company, Role::Agent)
        .member_of(&other, Role::Agent)
        .create()
        .await?;
    let mut ours = Conversation::factory().recycle(&company).create().await?;
    let mut theirs = Conversation::factory().recycle(&other).create().await?;
    update!(ours {
        assigned_user_id: agent.id
    })
    .await?;
    update!(theirs {
        assigned_user_id: agent.id
    })
    .await?;

    app.delete(format!("/{}/members/{}", company.slug, agent.id))
        .acting_as(&owner)
        .await
        .assert_redirect();

    app.get(format!("/{}", company.slug))
        .acting_as(&agent)
        .await
        .assert_status(404);
    app.get(format!("/{}", other.slug)).acting_as(&agent).await.assert_ok();
    assert_eq!(Conversation::find_or_fail(ours.id).await?.assigned_user_id, None);
    assert_eq!(
        Conversation::find_or_fail(theirs.id).await?.assigned_user_id,
        Some(agent.id)
    );

    Ok(())
}

#[laravel::test]
async fn teams_are_only_managed_from_inside(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let agent = User::factory().member_of(&company, Role::Agent).create().await?;
    let theirs = Company::factory().create().await?;
    let their_owner = User::factory().member_of(&theirs, Role::Owner).create().await?;
    let their_agent = User::factory().member_of(&theirs, Role::Agent).create().await?;
    invite(&app, &theirs, &their_owner, "ravi@example.com", "agent").await;
    let invitation = Invitation::query().first_or_fail().await?;

    app.put(format!("/{}/members/{}", company.slug, their_agent.id))
        .acting_as(&owner)
        .json(json!({ "role": "admin" }))
        .await
        .assert_status(404);
    for uri in [
        format!("members/{}", their_agent.id),
        format!("invitations/{}", invitation.id),
    ] {
        app.delete(format!("/{}/{uri}", company.slug))
            .acting_as(&owner)
            .await
            .assert_status(404);
    }
    app.get(format!("/{}/members", company.slug))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("members", 2)
        .has_count("invitations", 0);

    app.get(format!("/{}/members", company.slug))
        .acting_as(&agent)
        .await
        .assert_status(403);
    invite(&app, &company, &agent, "friend@example.com", "agent")
        .await
        .assert_status(403);
    app.delete(format!("/{}/members/{}", company.slug, owner.id))
        .acting_as(&agent)
        .await
        .assert_status(403);

    Ok(())
}

#[laravel::test]
async fn someone_without_a_company_is_told_what_to_do(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/NoCompany");

    Ok(())
}

async fn invite(app: &Application, company: &Company, user: &User, email: &str, role: &str) -> TestResponse {
    app.post(format!("/{}/invitations", company.slug))
        .acting_as(user)
        .json(json!({ "email": email, "role": role }))
        .await
}

fn last_link(mail: &mail::MailFake) -> String {
    let emails = mail.queued::<TeamInvitation>();

    emails.last().expect("an invitation was sent").mailable().url.clone()
}

fn account() -> serde_json::Value {
    json!({ "name": "Ravi", "password": "a-test-password", "password_confirmation": "a-test-password" })
}
