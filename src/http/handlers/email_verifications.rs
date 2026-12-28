use laravel::auth::{Authenticated, EmailVerification, InvalidVerificationLink, MustVerifyEmail};
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::url::InvalidSignature;

use crate::http::handlers::home;
use crate::models::User;

#[laravel::auth::page(verification_notice)]
pub async fn create(user: Authenticated<User>) -> Response {
    if user.has_verified_email() {
        return Redirect::intended(home::show, ()).into_response();
    }

    inertia::render("Auth/VerifyEmail", props! { "email" => &user.email }).into_response()
}

pub async fn store(user: Authenticated<User>, verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if user.has_verified_email() {
        return Ok(Redirect::intended(home::show, ()));
    }

    verification.send_link(&user).await?;

    inertia::flash("success", "We've sent you a new link.")?;

    Ok(redirect!(create))
}

#[laravel::auth::page(verify_email)]
pub async fn show(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if let Err(error) = verification.verify().await {
        if error.is::<InvalidSignature>() || error.is::<InvalidVerificationLink>() {
            inertia::flash(
                "error",
                "That link has expired or belongs to another account. Ask for a new one.",
            )?;

            return Ok(redirect!(create));
        }

        return Err(error);
    }

    Ok(Redirect::intended(home::show, ()))
}
