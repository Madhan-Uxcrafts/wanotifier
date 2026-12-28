use laravel::auth::Authenticated;
use laravel::inertia::{self, props};
use laravel::mail;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str;
use laravel::validation::invalid;

use crate::http::handlers::members;
use crate::mail::TeamInvitation;
use crate::models::{Company, Invitation, Role, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewInvitation {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    email: String,
    #[validate(required)]
    role: Role,
}

/// The page the emailed link opens.
pub async fn show(Params(token): Params<String>, request: Request) -> laravel::Result<Response> {
    let Some(invitation) = Invitation::for_token(&token).await? else {
        return Ok(inertia::render("Auth/InvitationExpired", ()).into_response());
    };
    let user: Option<User> = request.user().await?;
    let has_account = User::query().filter(User::email.eq(&invitation.email)).exists().await?;

    Ok(inertia::render(
        "Auth/Invitation",
        props! {
            token,
            company_name => &invitation.company.name,
            email => &invitation.email,
            has_account,
            signed_in_as => user.map(|user| user.email),
        },
    )
    .into_response())
}

/// Inviting the same address again sends a fresh link and ends the old one.
pub async fn store(
    company: Company,
    user: Authenticated<User>,
    Valid(input): Valid<NewInvitation>,
) -> laravel::Result<Redirect> {
    let role = user.role_in(&company).await?.or_abort(403)?;
    laravel::abort_unless(role.can_assign(input.role), 403)?;

    if company
        .users()
        .query()
        .filter(User::email.eq(&input.email))
        .exists()
        .await?
    {
        invalid!(email => "This person is already on your team.");
    }

    let token = str::random(40);
    let token_hash = Invitation::hash(&token);
    let expires_at = laravel::now() + Invitation::DAYS_VALID.days();

    match company
        .invitations()
        .filter(Invitation::email.eq(&input.email))
        .first()
        .await?
    {
        Some(mut invitation) => {
            laravel::abort_unless(role.can_assign(invitation.role), 403)?;
            update!(invitation {
                role: input.role,
                token_hash,
                expires_at
            })
            .await?;
        }
        None => {
            create!(Invitation {
                company: &company,
                email: &input.email,
                role: input.role,
                token_hash,
                expires_at,
            })
            .await?;
        }
    }

    mail::to(&input.email)
        .queue(TeamInvitation {
            company: company.name.clone(),
            app: laravel::config().app.name.clone(),
            inviter: user.name.clone(),
            url: route!(show, &token)?,
            days: Invitation::DAYS_VALID,
        })
        .await?;

    inertia::flash("success", format!("Invitation sent to {}.", input.email))?;

    Ok(redirect!(members::index, &company))
}

pub async fn destroy(company: Company, invitation: Invitation, user: Authenticated<User>) -> laravel::Result<Redirect> {
    let role = user.role_in(&company).await?.or_abort(403)?;
    laravel::abort_unless(role.can_assign(invitation.role), 403)?;

    invitation.delete().await?;

    inertia::flash("success", "Invitation cancelled.")?;

    Ok(redirect!(members::index, &company))
}
