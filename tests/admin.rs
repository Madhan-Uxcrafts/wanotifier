use app::models::{
    AdminAction, AdminActionKind, Company, Contact, Direction, Message, MessageStatus, Role, TemplateSend, User,
    WhatsAppAccount,
};
use laravel::http::Method;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn only_super_admins_can_find_the_admin_area(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let unverified = User::factory().super_admin().unverified().create().await?;

    for (method, uri) in [
        (Method::GET, "/admin".to_owned()),
        (Method::GET, "/admin/actions".to_owned()),
        (Method::PUT, format!("/admin/companies/{}/limit", company.slug)),
        (Method::POST, format!("/admin/companies/{}/suspension", company.slug)),
        (Method::DELETE, format!("/admin/companies/{}/suspension", company.slug)),
    ] {
        let request = || match method {
            Method::GET => app.get(&uri),
            Method::PUT => app.put(&uri).form(json!({ "daily_template_limit": 5 })),
            Method::POST => app.post(&uri),
            _ => app.delete(&uri),
        };

        request().await.assert_redirect_to("/login");
        request().acting_as(&owner).await.assert_not_found();
        request()
            .acting_as(&unverified)
            .await
            .assert_redirect_to("/verify-email");
    }

    app.assert_database_count("admin_actions", 0).await;

    Ok(())
}

#[laravel::test]
async fn companies_are_listed_with_their_owner_and_usage(app: Application) -> laravel::Result<()> {
    let admin = User::factory().super_admin().create().await?;
    let company = create!(Company::factory() { name: "Acme Traders", slug: "acme-traders" }).await?;
    create!(Company::factory() { name: "Globex", slug: "globex" }).await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    User::factory().member_of(&company, Role::Agent).create().await?;
    create!(WhatsAppAccount::factory() { company: &company }).await?;
    for (company_id, messages) in [(company.id, 3), (company.id, 4)] {
        create!(TemplateSend { company_id, messages }).await?;
    }
    for (direction, status) in [
        (Direction::Outbound, MessageStatus::Read),
        (Direction::Outbound, MessageStatus::Failed),
        (Direction::Inbound, MessageStatus::Received),
    ] {
        create!(Message {
            company: &company,
            contact: Contact::factory().recycle(&company),
            direction,
            body: "Hello",
            status,
        })
        .await?;
    }

    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Admin/Companies")
        .has_count("results.data", 2)
        .has_count("companies", 0);
    app.get("/admin?search=acme")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .has_count("results.data", 1)
        .equals(
            "results.data.0.owners",
            json!([{ "name": owner.name, "email": owner.email }]),
        )
        .equals("results.data.0.team_size", 2)
        .equals("results.data.0.whatsapp_connected", true)
        .equals("results.data.0.sent_last_30_days", 1)
        .equals("results.data.0.templates_today", 7);

    Ok(())
}

#[laravel::test]
async fn suspending_locks_a_company_out_until_it_is_reactivated(app: Application) -> laravel::Result<()> {
    let admin = User::factory().super_admin().create().await?;
    let company = Company::factory().create().await?;
    let owner = User::factory().member_of(&company, Role::Owner).create().await?;
    let home = format!("/{}", company.slug);
    let suspension = format!("/admin/companies/{}/suspension", company.slug);

    // Pressing the button twice is logged once...
    for _ in 0..2 {
        app.post(&suspension).acting_as(&admin).await.assert_redirect();
    }
    app.get(&home).acting_as(&owner).await.assert_forbidden();

    app.delete(&suspension).acting_as(&admin).await.assert_redirect();
    app.get(&home).acting_as(&owner).await.assert_ok();

    let actions = AdminAction::query().order_by(AdminAction::id).get().await?;
    let kinds: Vec<_> = actions.iter().map(|action| action.action).collect();
    assert_eq!(kinds, [AdminActionKind::Suspended, AdminActionKind::Reactivated]);
    assert_eq!(actions[0].user_id, Some(admin.id));
    assert_eq!(actions[0].company_name, company.name);

    Ok(())
}

#[laravel::test]
async fn changing_a_limit_is_validated_and_logged(app: Application) -> laravel::Result<()> {
    let admin = User::factory().super_admin().create().await?;
    let company = create!(Company::factory() { daily_template_limit: 1000 }).await?;
    let uri = format!("/admin/companies/{}/limit", company.slug);

    app.put(&uri)
        .acting_as(&admin)
        .json(json!({ "daily_template_limit": -1 }))
        .await
        .assert_invalid(&["daily_template_limit"]);
    app.put(&uri)
        .acting_as(&admin)
        .json(json!({ "daily_template_limit": 250 }))
        .await
        .assert_redirect();

    assert_eq!(Company::find_or_fail(company.id).await?.daily_template_limit, 250);
    app.get("/admin/actions")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .has_count("actions.data", 1)
        .equals("actions.data.0.action", "limit_changed")
        .equals("actions.data.0.details", "1000 → 250 a day");

    Ok(())
}

#[laravel::test]
async fn super_admins_see_companies_but_not_what_is_inside(app: Application) -> laravel::Result<()> {
    let admin = User::factory().super_admin().create().await?;
    let company = Company::factory().create().await?;

    app.get("/").acting_as(&admin).await.assert_redirect_to("/admin");
    app.get(format!("/{}/conversations", company.slug))
        .acting_as(&admin)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn only_the_command_makes_and_unmakes_super_admins(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { email: "asha@example.com" }).await?;

    for (options, expected) in [("", true), (" --revoke", false)] {
        app.command(&format!("users:super-admin Asha@example.com{options}"))
            .await
            .assert_successful();
        assert_eq!(User::find_or_fail(user.id).await?.is_super_admin, expected);
    }

    app.post("/register")
        .json(json!({
            "name": "Mallory",
            "company_name": "Mallory Ltd",
            "email": "mallory@example.com",
            "password": "a-long-test-password",
            "password_confirmation": "a-long-test-password",
            "is_super_admin": true,
        }))
        .await;
    app.assert_database_missing("users", json!({ "is_super_admin": true }))
        .await;

    Ok(())
}

#[laravel::test]
async fn the_command_can_create_a_super_admin(app: Application) -> laravel::Result<()> {
    let question = "Create a super admin with this email?";

    app.command("users:super-admin new@example.com --revoke").await;
    app.command("users:super-admin new@example.com")
        .expects_confirmation(question, false)
        .await;
    app.assert_database_count("users", 0).await;

    app.command("users:super-admin New@example.com")
        .expects_confirmation(question, true)
        .expects_question("What is their name?", "Asha")
        .expects_password("Choose a password", "a-test-password")
        .await
        .assert_successful();

    app.post("/login")
        .form([("email", "new@example.com"), ("password", "a-test-password")])
        .await
        .assert_redirect();
    let admin = User::first_where(User::email.eq("new@example.com"))
        .await?
        .expect("the user was created");
    app.get("/admin").acting_as(&admin).await.assert_ok();

    Ok(())
}
