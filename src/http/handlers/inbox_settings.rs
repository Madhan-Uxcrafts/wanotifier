use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{ModelList, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::teams::are_members;
use crate::models::{AutoAssign, Company, InboxSetting, Team, User};

#[laravel::input(fills = InboxSetting)]
#[validate(authenticated)]
pub struct InboxSettingsForm {
    auto_assign: AutoAssign,
    #[validate(exists(Team::id, filter = Team::company_id.eq(route::<Company>())))]
    auto_assign_team_id: Option<i64>,
    #[fill(skip)]
    #[serde(default)]
    #[validate(max_items(500))]
    user_ids: Vec<u64>,
    #[serde(default)]
    sends_read_receipts: bool,
    #[serde(default)]
    saves_new_contacts: bool,
}

pub async fn edit(company: Company) -> laravel::Result<Page> {
    let settings = InboxSetting::of(company.id).await?;
    let user_ids = settings.users().get().await?.keys();
    let teams = company
        .teams()
        .with_count(Team::users)
        .order_by(Team::name)
        .get()
        .await?;
    let users = company.users().query().order_by(User::name).get().await?;

    Ok(inertia::render(
        "InboxSettings/Edit",
        props! { settings, user_ids, teams, users },
    ))
}

pub async fn update(company: Company, Valid(input): Valid<InboxSettingsForm>) -> laravel::Result<Redirect> {
    if input.auto_assign == AutoAssign::Team && input.auto_assign_team_id.is_none() {
        invalid!(auto_assign_team_id => "Choose a team.");
    }
    if input.auto_assign == AutoAssign::People && input.user_ids.is_empty() {
        invalid!(user_ids => "Choose at least one person.");
    }
    if !are_members(&company, &input.user_ids).await? {
        invalid!(user_ids => "Choose people who work in this company.");
    }

    let mut settings = InboxSetting::of(company.id).await?;
    db::transaction(async |_| {
        update!(settings { ..&input }).await?;
        settings.users().sync(&input.user_ids).await?;

        Ok(())
    })
    .await?;

    inertia::flash("success", "Inbox settings saved.")?;

    Ok(redirect!(edit, &company))
}
