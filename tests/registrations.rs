use app::models::{Company, Role, User};
use laravel::auth::{ResetPasswordEmail, VerificationEmail};
use laravel::mail;
use laravel::testing::prelude::*;

fn registration(company: &str, email: &str) -> serde_json::Value {
    json!({
        "company_name": company,
        "name": "Asha",
        "email": email,
        "password": "a-test-password",
        "password_confirmation": "a-test-password",
    })
}

#[laravel::test]
async fn signing_up_creates_a_company_that_opens_once_the_email_is_verified(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    app.post("/register")
        .json(registration("Acme Traders", "Asha@Example.com"))
        .await
        .assert_redirect_to("/verify-email");

    let user = User::query()
        .filter(User::email.eq("asha@example.com"))
        .first_or_fail()
        .await?;
    let company = Company::query()
        .filter(Company::slug.eq("acme-traders"))
        .first_or_fail()
        .await?;
    assert_eq!(user.role_in(&company).await?, Some(Role::Owner));

    for page in ["/", "/acme-traders", "/acme-traders/contacts", "/acme-traders/members"] {
        app.get(page).acting_as(&user).await.assert_redirect_to("/verify-email");
    }

    let emails = mail.queued::<VerificationEmail>();
    let link = &emails[0].mailable().url;
    let stranger = User::factory().unverified().create().await?;
    app.get(link)
        .acting_as(&stranger)
        .await
        .assert_redirect_to("/verify-email");
    assert!(User::find_or_fail(stranger.id).await?.email_verified_at.is_none());

    app.get(link).acting_as(&user).await.assert_redirect_to("/");
    let user = User::find_or_fail(user.id).await?;
    app.get("/acme-traders").acting_as(&user).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_company_never_takes_over_an_address_in_use(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let existing = create_company("acme").await?;

    for (name, email) in [
        ("Acme", "a@example.com"),
        ("Verify Email", "b@example.com"),
        ("★★★", "c@example.com"),
    ] {
        app.post("/register")
            .json(registration(name, email))
            .await
            .assert_redirect_to("/verify-email");
        let user = User::query().filter(User::email.eq(email)).first_or_fail().await?;
        let company = user.home_company().await?.expect("a company was created");

        assert_eq!(company.name, name);
        assert_ne!(company.id, existing.id);
        assert!(!company.slug.is_empty() && !Company::is_reserved_slug(&company.slug));
    }

    assert_eq!(existing.users().query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn an_email_can_only_sign_up_once(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/register")
        .json(registration("Acme", &user.email.to_uppercase()))
        .await
        .assert_invalid(&["email"]);
    app.assert_database_count("companies", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_forgotten_password_can_be_replaced_once(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/forgot-password")
        .json(json!({ "email": user.email }))
        .await
        .assert_redirect_to("/forgot-password");
    app.post("/forgot-password")
        .json(json!({ "email": "nobody@example.com" }))
        .await
        .assert_redirect_to("/forgot-password");
    mail.assert_queued_times::<ResetPasswordEmail>(1);

    let emails = mail.queued::<ResetPasswordEmail>();
    let token = emails[0].mailable().token.clone();
    let input = json!({
        "token": token,
        "email": user.email,
        "password": "another-password",
        "password_confirmation": "another-password",
    });
    app.post("/reset-password")
        .json(input.clone())
        .await
        .assert_redirect_to("/login");
    app.post("/reset-password").json(input).await.assert_invalid(&["email"]);
    app.get(format!("/reset-password/{token}?email={}", user.email))
        .await
        .assert_redirect_to("/forgot-password");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "another-password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

async fn create_company(slug: &str) -> laravel::Result<Company> {
    laravel::model::create!(Company { name: slug, slug }).await
}
