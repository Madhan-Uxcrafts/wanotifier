use laravel::auth::Authenticated;
use laravel::prelude::*;

use crate::actions::invitations::accept;
use crate::http::handlers::{dashboard, invitations};
use crate::models::{Invitation, User};

/// Being behind sign-in, this brings a guest who has an account back to the invitation once they sign in.
pub async fn create(Params(token): Params<String>) -> laravel::Result<Redirect> {
    Ok(redirect!(invitations::show, &token))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Params(token): Params<String>,
) -> laravel::Result<Redirect> {
    let invitation = Invitation::for_token(&token).await?.or_abort(404)?;
    laravel::abort_unless(user.email == invitation.email, 403)?;

    accept(&invitation, &mut user).await?;

    Ok(redirect!(dashboard::show, &*invitation.company))
}
