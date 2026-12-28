use app::models::{Company, Role, User};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_are_sent_to_the_login_page(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/Login");
}

#[laravel::test]
async fn team_members_can_sign_in(app: Application) -> laravel::Result<()> {
    let company = Company::factory().create().await?;
    let user = User::factory().member_of(&company, Role::Agent).create().await?;

    let response = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    response.assert_redirect_to("/").assert_authenticated_as(&user);

    app.get(format!("/{}", company.slug))
        .with_cookies_from(&response)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("auth.user.email", user.email.as_str());

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_is_rejected(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { password: "password" }).await?;

    app.post("/login")
        .from("/login")
        .form([("email", user.email.as_str()), ("password", "wrong")])
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn team_members_can_sign_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/logout")
        .acting_as(&user)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn files_browsers_ask_for_never_touch_the_session(app: Application) -> laravel::Result<()> {
    for (path, status) in [
        ("/favicon.ico", 200),
        ("/robots.txt", 200),
        ("/apple-touch-icon.png", 404),
        ("/.env", 404),
        ("/..%2F.env", 404),
        ("/%2e%2e%2f.env", 404),
    ] {
        app.get(path)
            .await
            .assert_status(status)
            .assert_cookie_missing("laravel_session");
    }

    Ok(())
}
