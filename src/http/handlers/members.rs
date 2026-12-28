use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{joined, update};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Company, Conversation, Invitation, Membership, Role, User};

#[laravel::input]
#[validate(authenticated)]
pub struct MemberRole {
    #[validate(required)]
    role: Role,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let members: Vec<_> = company
        .users()
        .joined()
        .query(|users| users.order_by(User::name))
        .get()
        .await?
        .iter()
        .map(|user| json!({ "id": user.id, "name": user.name, "email": user.email, "role": user.join.role }))
        .collect();
    let invitations = company.invitations().order_by(Invitation::email).get().await?;

    Ok(inertia::render("Members/Index", props! { members, invitations }))
}

pub async fn update(
    company: Company,
    member: User,
    user: Authenticated<User>,
    Valid(input): Valid<MemberRole>,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let role = ensure_can_change(&company, &user, &member).await?;
        laravel::abort_unless(role.can_assign(input.role), 403)?;

        company
            .users()
            .update_join_row(&member, joined!(Membership { role: input.role }))
            .await?;

        Ok(())
    })
    .await?;

    inertia::flash("success", "Role changed.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(company: Company, member: User, user: Authenticated<User>) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        ensure_can_change(&company, &user, &member).await?;

        update!(company.conversations().filter(Conversation::assigned_user_id.eq(member.id)) {
            assigned_user_id: None::<u64>,
        })
        .await?;
        company.users().detach(&member).await?;

        Ok(())
    })
    .await?;

    inertia::flash("success", "Removed from the team. Their open chats are now unassigned.")?;

    Ok(redirect!(index, &company))
}

/// Nobody can change themselves, so whoever makes a change stays an owner and a company never loses its last one.
/// The lock keeps that true when two owners change each other at once.
async fn ensure_can_change(company: &Company, user: &User, member: &User) -> laravel::Result<Role> {
    Company::query()
        .filter(Company::id.eq(company.id))
        .lock_for_update()
        .first_or_fail()
        .await?;

    let role = user.role_in(company).await?.or_abort(403)?;
    let theirs = member.role_in(company).await?.or_abort(404)?;
    laravel::abort_if(user.id == member.id || !role.can_assign(theirs), 403)?;

    Ok(role)
}
