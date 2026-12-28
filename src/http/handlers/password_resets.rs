use laravel::auth::Passwords;
use laravel::hash::Password;
use laravel::inertia::{self, props};
use laravel::prelude::*;

use crate::http::handlers::{password_reset_links, sessions};
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct ResetPassword {
    #[validate(required)]
    token: String,
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

#[laravel::query]
pub struct ResetLink {
    #[default]
    email: String,
}

#[laravel::auth::page(reset_password)]
pub async fn create(
    passwords: Passwords<User>,
    Params(token): Params<String>,
    Query(ResetLink { email }): Query<ResetLink>,
) -> laravel::Result<Response> {
    if passwords.validate(&email, &token).await?.is_none() {
        inertia::flash(
            "error",
            "That reset link has expired or was already used. Ask for a new one.",
        )?;

        return Ok(redirect!(password_reset_links::create).into_response());
    }

    Ok(inertia::render("Auth/ResetPassword", props! { token, email }).into_response())
}

pub async fn store(passwords: Passwords<User>, Valid(input): Valid<ResetPassword>) -> laravel::Result<Redirect> {
    passwords.reset(&input.email, &input.token, &input.password).await?;

    inertia::flash("success", "Your password has been changed. Sign in with the new one.")?;

    Ok(redirect!(sessions::create))
}
