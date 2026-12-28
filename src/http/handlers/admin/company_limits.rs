use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::models::{AdminAction, AdminActionKind, Company, User};

#[laravel::input]
#[validate(authenticated)]
pub struct LimitForm {
    #[validate(required, min_value(0), max_value(1_000_000))]
    daily_template_limit: i64,
}

pub async fn update(
    mut company: Company,
    user: Authenticated<User>,
    Valid(input): Valid<LimitForm>,
) -> laravel::Result<Redirect> {
    let (old, new) = (company.daily_template_limit, input.daily_template_limit);

    if old != new {
        db::transaction(async |_| {
            update!(company {
                daily_template_limit: new
            })
            .await?;
            AdminAction::record(
                &user,
                &company,
                AdminActionKind::LimitChanged,
                Some(format!("{old} → {new} a day")),
            )
            .await
        })
        .await?;
    }

    inertia::flash(
        "success",
        format!("{} can send {new} template messages a day.", company.name),
    )?;

    Ok(Redirect::back())
}
