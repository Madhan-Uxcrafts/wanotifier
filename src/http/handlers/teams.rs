use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{AutoAssign, Company, InboxSetting, Team, User};

#[laravel::input]
#[validate(authenticated)]
pub struct TeamForm {
    #[validate(required, max_length(60))]
    name: String,
    #[serde(default)]
    #[validate(max_items(500))]
    user_ids: Vec<u64>,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let teams = company
        .teams()
        .with(Team::users.query(|users| users.order_by(User::name)))
        .order_by(Team::name)
        .get()
        .await?;
    let users = company.users().query().order_by(User::name).get().await?;

    Ok(inertia::render("Teams/Index", props! { teams, users }))
}

pub async fn store(company: Company, Valid(input): Valid<TeamForm>) -> laravel::Result<Redirect> {
    check(&company, &input, None).await?;

    db::transaction(async |_| {
        let team = create!(Team {
            company: &company,
            name: &input.name
        })
        .await?;
        team.users().sync(&input.user_ids).await?;

        Ok(())
    })
    .await?;

    inertia::flash("success", "Team created.")?;

    Ok(redirect!(index, &company))
}

pub async fn update(company: Company, mut team: Team, Valid(input): Valid<TeamForm>) -> laravel::Result<Redirect> {
    check(&company, &input, Some(team.id)).await?;

    db::transaction(async |_| {
        update!(team { name: &input.name }).await?;
        team.users().sync(&input.user_ids).await?;

        Ok(())
    })
    .await?;

    inertia::flash("success", "Team saved.")?;

    Ok(redirect!(index, &company))
}

pub async fn destroy(company: Company, team: Team) -> laravel::Result<Redirect> {
    let settings = InboxSetting::of(company.id).await?;
    if settings.auto_assign == AutoAssign::Team && settings.auto_assign_team_id == Some(team.id) {
        inertia::flash(
            "error",
            "New chats go to this team. Choose someone else in the inbox settings first.",
        )?;
        return Ok(redirect!(index, &company));
    }

    team.delete().await?;

    inertia::flash(
        "success",
        "Team deleted. Its chats stay with the people who handle them.",
    )?;

    Ok(redirect!(index, &company))
}

async fn check(company: &Company, input: &TeamForm, ignore: Option<i64>) -> laravel::Result<()> {
    let is_taken = company
        .teams()
        .filter(Team::name.eq(&input.name))
        .when_some(ignore, |teams, id| teams.filter(Team::id.ne(id)))
        .exists()
        .await?;
    if is_taken {
        invalid!(name => "Another team already has this name.");
    }
    if !are_members(company, &input.user_ids).await? {
        invalid!(user_ids => "Choose people who work in this company.");
    }

    Ok(())
}

pub(super) async fn are_members(company: &Company, ids: &[u64]) -> laravel::Result<bool> {
    let members = company.users().query().filter(User::id.is_in(ids)).count().await?;
    let distinct: std::collections::HashSet<&u64> = ids.iter().collect();

    Ok(members == u64::try_from(distinct.len())?)
}
