use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::actions::replies;
use crate::actions::reports::{Period, RESULTS_PAGES, ReportName, Scope};
use crate::models::Company;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DateRange {
    Today,
    #[serde(rename = "last_7_days")]
    Last7Days,
    #[serde(rename = "last_30_days")]
    Last30Days,
    ThisMonth,
    Custom,
}

#[laravel::query]
pub struct ReportFilters {
    #[default = DateRange::Last7Days]
    range: DateRange,
    from: Option<Date>,
    to: Option<Date>,
    #[default = 7]
    #[validate(min_value(1), max_value(30))]
    reply_days: i64,
}

impl ReportFilters {
    pub(super) fn scope(&self, company: Company) -> laravel::Result<Scope> {
        let today = laravel::now().in_tz(&company.timezone)?.date();
        let (from, to) = match self.range {
            DateRange::Today => (today, today),
            DateRange::Last7Days => (today - 6.days(), today),
            DateRange::Last30Days => (today - 29.days(), today),
            DateRange::ThisMonth => (today.first_of_month(), today),
            DateRange::Custom => (
                self.from.or(self.to).unwrap_or(today).min(today),
                self.to.unwrap_or(today).min(today),
            ),
        };

        Ok(Scope {
            period: Period::new(from, to, &company.timezone)?,
            reply_days: self.reply_days,
            company,
        })
    }
}

#[derive(Serialize)]
struct Listing {
    title: &'static str,
    description: &'static str,
    path: String,
}

pub async fn index() -> Page {
    let reports: Vec<Listing> = ReportName::ALL
        .into_iter()
        .map(|report| Listing {
            title: report.title(),
            description: report.description(),
            path: format!("/reports/{}", key(report)),
        })
        .chain(RESULTS_PAGES.iter().map(|page| Listing {
            title: page.title,
            description: page.description,
            path: page.path.to_owned(),
        }))
        .collect();

    inertia::render("Reports/Index", props! { reports })
}

pub async fn show(
    company: Company,
    Params((_, name)): Params<(String, String)>,
    Query(filters): Query<ReportFilters>,
) -> laravel::Result<Page> {
    let name = find(&name)?;
    let scope = filters.scope(company)?;
    let report = Box::pin(name.build(&scope)).await?;

    Ok(inertia::render(
        "Reports/Show",
        props! {
            slug => name,
            title => name.title(),
            report,
            filters => json!({
                "range": filters.range,
                "from": scope.period.from,
                "to": scope.period.to,
                "reply_days": name.counts_replies().then_some(filters.reply_days),
            }),
            today => laravel::now().in_tz(&scope.company.timezone)?.date(),
            max_reply_days => replies::MAX_DAYS,
            timezone => scope.company.timezone,
            currency => scope.company.currency,
        },
    ))
}

pub(super) fn find(name: &str) -> laravel::Result<ReportName> {
    ReportName::ALL
        .into_iter()
        .find(|report| key(*report) == name)
        .or_abort(404)
}

/// The report's name in addresses.
fn key(report: ReportName) -> String {
    json!(report).as_str().unwrap_or_default().to_owned()
}
