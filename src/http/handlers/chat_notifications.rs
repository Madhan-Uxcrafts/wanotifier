use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::model::joined;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{Company, Membership, User};

/// How long chats may stay unread before the email, in minutes.
const WAITS: [i32; 5] = [15, 30, 60, 240, 1440];

#[laravel::input]
#[validate(authenticated)]
pub struct ChatNotificationForm {
    unread_email_minutes: Option<i32>,
}

pub async fn edit(company: Company, user: Authenticated<User>) -> laravel::Result<Page> {
    let member = company.users().joined().find_or_fail(user.id).await?;

    Ok(inertia::render(
        "ChatNotifications/Edit",
        props! { unread_email_minutes => member.join.unread_email_minutes },
    ))
}

pub async fn update(
    company: Company,
    user: Authenticated<User>,
    Valid(input): Valid<ChatNotificationForm>,
) -> laravel::Result<Redirect> {
    if input
        .unread_email_minutes
        .is_some_and(|minutes| !WAITS.contains(&minutes))
    {
        invalid!(unread_email_minutes => "Choose one of the options.");
    }

    company
        .users()
        .update_join_row(
            &*user,
            joined!(Membership {
                unread_email_minutes: input.unread_email_minutes
            }),
        )
        .await?;

    inertia::flash("success", "Your notifications are saved.")?;

    Ok(redirect!(edit, &company))
}
