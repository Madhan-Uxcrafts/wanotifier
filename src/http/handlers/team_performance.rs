use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;

use crate::actions::team_performance::{self, Period};
use crate::models::{Company, Team, User};

const LONGEST_DAYS: i32 = 366;

#[laravel::query]
pub struct PerformanceFilters {
    from: Option<Date>,
    to: Option<Date>,
    team: Option<i64>,
    member: Option<u64>,
}

pub async fn show(company: Company, Query(filters): Query<PerformanceFilters>) -> laravel::Result<Page> {
    let today = laravel::now().in_tz(&company.timezone)?.date();
    let to = filters.to.unwrap_or(today).min(today);
    let from = filters.from.unwrap_or(to.minus(29.days())).min(to);
    let teams = company.teams().order_by(Team::name).get().await?;
    let users = company.users().query().order_by(User::name).get().await?;

    let period = Period {
        from: from.max(to.minus((LONGEST_DAYS - 1).days())),
        to,
        // Another company's team or member is like an unknown one: the filter doesn't apply...
        team_id: filters.team.filter(|id| teams.iter().any(|team| team.id == *id)),
        user_id: filters.member.filter(|id| users.iter().any(|user| user.id == *id)),
    };
    let report = team_performance::report(&company, &period).await?;

    Ok(inertia::render(
        "Reports/Team",
        props! {
            report,
            teams,
            users,
            timezone => company.timezone.clone(),
            filters => props! {
                from => period.from,
                to => period.to,
                team => period.team_id,
                member => period.user_id,
            },
        },
    ))
}
