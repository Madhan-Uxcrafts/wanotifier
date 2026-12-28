use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::model::joined;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use crate::actions::assignments::{self, CannotAssign};
use crate::models::{ChatAccess, Company, ConversationStatus, Invitation, Membership, Role, User};

#[laravel::input]
#[validate(authenticated)]
pub struct MemberRole {
    #[validate(required)]
    role: Role,
    /// Which chats they see as an agent. Leaving it out keeps what they have.
    chat_access: Option<ChatAccess>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Removal {
    /// Who gets their open chats, or nobody.
    new_assignee_id: Option<u64>,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let open_chats: HashMap<u64, i64> = db::table("conversations")
        .filter(col("company_id").eq(company.id) & col("status").eq(ConversationStatus::Open))
        .filter(col("assigned_user_id").is_not_null())
        .group_by(["assigned_user_id"])
        .select(("assigned_user_id", col("*").count().alias("chats")))
        .get::<(u64, i64)>()
        .await?
        .into_iter()
        .collect();
    let members: Vec<_> = company
        .users()
        .joined()
        .query(|users| users.order_by(User::name))
        .get()
        .await?
        .iter()
        .map(|user| {
            json!({
                "id": user.id,
                "name": user.name,
                "email": user.email,
                "role": user.join.role,
                "chat_access": user.join.chat_access,
                "open_chats": open_chats.get(&user.id).copied().unwrap_or(0),
            })
        })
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
        if let Some(chat_access) = input.chat_access {
            company
                .users()
                .update_join_row(&member, joined!(Membership { chat_access }))
                .await?;
        }

        Ok(())
    })
    .await?;

    inertia::flash("success", "Changes saved.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(
    company: Company,
    member: User,
    user: Authenticated<User>,
    Valid(input): Valid<Removal>,
) -> laravel::Result<Redirect> {
    // A message that arrives for one of their chats at the same moment may make this start again...
    let removed = db::transaction_with_attempts(3, async |_| {
        ensure_can_change(&company, &user, &member).await?;

        company.users().detach(&member).await?;
        for (table, owner, owners) in [
            ("team_user", "team_id", "teams"),
            ("inbox_setting_user", "inbox_setting_id", "inbox_settings"),
        ] {
            let ours = db::table(owners)
                .select(["id"])
                .filter(col("company_id").eq(company.id));
            db::table(table)
                .filter(col("user_id").eq(member.id) & col(owner).is_in(ours))
                .delete()
                .await?;
        }

        assignments::hand_over(company.id, &member, input.new_assignee_id, &user).await
    })
    .await;

    match removed {
        Err(error) if error.is::<CannotAssign>() => invalid!(new_assignee_id => error.to_string()),
        result => result?,
    }

    let chats = if input.new_assignee_id.is_some() {
        "Their open chats have a new owner."
    } else {
        "Their open chats are now unassigned."
    };
    inertia::flash("success", format!("Removed from the company. {chats}"))?;

    Ok(redirect!(index, &company))
}

/// Nobody can change themselves, so whoever makes a change stays an owner and a company never loses its last one.
/// The lock keeps that true when two owners change each other at once.
async fn ensure_can_change(company: &Company, user: &User, member: &User) -> laravel::Result<Role> {
    Company::lock(company.id).await?;

    let role = user.role_in(company).await?.or_abort(403)?;
    let theirs = member.role_in(company).await?.or_abort(404)?;
    laravel::abort_if(user.id == member.id || !role.can_assign(theirs), 403)?;

    Ok(role)
}
