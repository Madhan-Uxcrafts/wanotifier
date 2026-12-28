use laravel::auth::{Auth, EmailVerification};
use laravel::db;
use laravel::hash::Password;
use laravel::inertia::{self, Page};
use laravel::model::create;
use laravel::prelude::*;

use crate::actions::companies;
use crate::http::handlers::email_verifications;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Registration {
    #[validate(required, max_length(100))]
    company_name: String,
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

pub async fn create() -> Page {
    inertia::render("Auth/Register", ())
}

pub async fn store(
    auth: Auth<User>,
    verification: EmailVerification<User>,
    Valid(input): Valid<Registration>,
) -> laravel::Result<Redirect> {
    let user = db::transaction(async |_| {
        let user = create!(User {
            name: &input.name,
            email: &input.email,
            password: &input.password,
        })
        .await?;
        companies::found(&input.company_name, &user).await?;

        Ok(user)
    })
    .await?;

    auth.login(&user).await?;
    verification.send_link(&user).await?;

    Ok(redirect!(email_verifications::create))
}
