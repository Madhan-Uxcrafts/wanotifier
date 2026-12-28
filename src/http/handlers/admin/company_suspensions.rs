use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::models::{AdminAction, AdminActionKind, Company, CompanyStatus, User};

pub async fn store(company: Company, user: Authenticated<User>) -> laravel::Result<Redirect> {
    let name = company.name.clone();
    change(company, &user, CompanyStatus::Suspended, AdminActionKind::Suspended).await?;
    inertia::flash("success", format!("{name} is suspended."))?;

    Ok(Redirect::back())
}

pub async fn destroy(company: Company, user: Authenticated<User>) -> laravel::Result<Redirect> {
    let name = company.name.clone();
    change(company, &user, CompanyStatus::Active, AdminActionKind::Reactivated).await?;
    inertia::flash("success", format!("{name} is active again."))?;

    Ok(Redirect::back())
}

async fn change(
    mut company: Company,
    user: &User,
    status: CompanyStatus,
    action: AdminActionKind,
) -> laravel::Result<()> {
    if company.status == status {
        return Ok(());
    }

    db::transaction(async |_| {
        update!(company { status: status }).await?;
        AdminAction::record(user, &company, action, None).await
    })
    .await
}
