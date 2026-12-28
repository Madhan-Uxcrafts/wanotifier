use laravel::auth::Auth;
use laravel::db;
use laravel::hash::Password;
use laravel::model::create;
use laravel::prelude::*;

use crate::actions::invitations::accept;
use crate::http::handlers::{dashboard, invitations};
use crate::models::{Invitation, User};

#[laravel::input]
#[validate(anyone)]
pub struct InvitedAccount {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

pub async fn store(
    auth: Auth<User>,
    Params(token): Params<String>,
    Valid(input): Valid<InvitedAccount>,
) -> laravel::Result<Redirect> {
    let invitation = Invitation::for_token(&token).await?.or_abort(404)?;

    if User::query().filter(User::email.eq(&invitation.email)).exists().await? {
        return Ok(redirect!(invitations::show, &token));
    }

    let user = db::transaction(async |_| {
        let mut user = create!(User {
            name: &input.name,
            email: &invitation.email,
            password: &input.password,
        })
        .await?;
        accept(&invitation, &mut user).await?;

        Ok(user)
    })
    .await?;

    auth.login(&user).await?;

    Ok(redirect!(dashboard::show, &*invitation.company))
}
