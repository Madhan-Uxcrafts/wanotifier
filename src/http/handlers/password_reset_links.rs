use laravel::auth::Passwords;
use laravel::inertia::{self, Page};
use laravel::prelude::*;

use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct ForgotPassword {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
}

pub async fn create() -> Page {
    inertia::render("Auth/ForgotPassword", ())
}

pub async fn store(passwords: Passwords<User>, Valid(input): Valid<ForgotPassword>) -> laravel::Result<Redirect> {
    passwords.send_reset_link(&input.email).await?;

    inertia::flash("success", "If that email has an account, we've sent it a reset link.")?;

    Ok(redirect!(create))
}
