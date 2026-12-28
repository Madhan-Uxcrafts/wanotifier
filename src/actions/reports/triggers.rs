use std::collections::HashMap;

use laravel::db::{self, AssertSqlSafe, Builder, col};
use laravel::time::civil::Date;

use super::prices::Prices;
use super::tally::{Outcome, Tally, cost_columns, cost_note};
use super::{Cell, Chart, Column, Figure, Kind, Report, Scope, Table, local_day};
use crate::models::{MessageStatus, Trigger, TriggerRequestStatus};

const MAX_REASONS: u64 = 100;

#[derive(db::FromRow)]
struct Requests {
    trigger_id: i64,
    requests: i64,
    skipped: i64,
    rejected: i64,
}

#[derive(db::FromRow)]
struct Day {
    day: Date,
    status: TriggerRequestStatus,
    requests: i64,
}

#[derive(db::FromRow)]
struct Messages {
    trigger_id: i64,
    status: MessageStatus,
    billable: Option<bool>,
    pricing_category: Option<String>,
    calling_code: Option<String>,
    messages: i64,
}

#[derive(db::FromRow)]
struct Reason {
    trigger_id: i64,
    error: Option<String>,
    times: i64,
}

pub async fn build(scope: &Scope) -> laravel::Result<Report> {
    let prices = Prices::of(&scope.company).await?;
    let triggers = scope.company.triggers().order_by(Trigger::title).get().await?;

    let rejected = TriggerRequestStatus::Rejected;
    let requests: HashMap<i64, Requests> = requests_in_period(scope)?
        .select(["r.trigger_id"])
        .add_select([
            db::raw!("COUNT(*)").alias("requests"),
            db::raw!("CAST(SUM(r.skipped) AS bigint)").alias("skipped"),
            db::raw!("COUNT(CASE WHEN r.status = {rejected} THEN 1 END)").alias("rejected"),
        ])
        .group_by(["r.trigger_id"])
        .get::<Requests>()
        .await?
        .into_iter()
        .map(|requests| (requests.trigger_id, requests))
        .collect();
    let contacts: HashMap<i64, i64> = messages_in_period(scope)?
        .select(["r.trigger_id"])
        .add_select([db::raw!("COUNT(DISTINCT m.contact_id)").alias("contacts")])
        .group_by(["r.trigger_id"])
        .get::<(i64, i64)>()
        .await?
        .into_iter()
        .collect();
    let all_contacts: i64 = messages_in_period(scope)?
        .value(db::raw!("COUNT(DISTINCT m.contact_id)"))
        .await?
        .unwrap_or(0);

    let mut results: HashMap<i64, Tally> = HashMap::new();
    let mut total = Tally::default();
    for group in outcomes(scope).await? {
        let outcome = Outcome {
            status: group.status,
            billable: group.billable,
            pricing_category: group.pricing_category,
            calling_code: group.calling_code,
            messages: group.messages,
        };
        results.entry(group.trigger_id).or_default().add(&outcome, &prices);
        total.add(&outcome, &prices);
    }

    let mut figures = vec![
        Figure::number("Requests", requests.values().map(|requests| requests.requests).sum()),
        Figure::number("Different contacts", all_contacts),
        Figure::number(
            "Rejected requests",
            requests.values().map(|requests| requests.rejected).sum(),
        ),
    ];
    figures.extend(total.figures(&prices));

    Ok(Report {
        figures,
        charts: vec![requests_chart(scope).await?],
        tables: vec![
            comparison(&triggers, &requests, &contacts, &results, &prices),
            reasons(scope, &triggers).await?,
        ],
        notes: vec![
            "Messages count on the day of the request, also when they went out after a delay.".to_owned(),
            "“Skipped people” were in a request but couldn’t be written to, for example because they opted out."
                .to_owned(),
            cost_note(&prices),
        ],
    })
}

fn requests_in_period(scope: &Scope) -> laravel::Result<Builder> {
    let triggers = db::table("triggers")
        .select(["id"])
        .filter(col("company_id").eq(scope.company.id));

    Ok(db::table("trigger_requests as r")
        .filter(col("r.trigger_id").is_in(triggers))
        .filter(col("r.created_at").ge(scope.period.starts_at()?) & col("r.created_at").lt(scope.period.ends_at()?)))
}

fn messages_in_period(scope: &Scope) -> laravel::Result<Builder> {
    Ok(requests_in_period(scope)?.join("messages as m", col("m.trigger_request_id").eq(col("r.id"))))
}

async fn outcomes(scope: &Scope) -> laravel::Result<Vec<Messages>> {
    let outcome = ["m.status", "m.billable", "m.pricing_category", "m.calling_code"];

    messages_in_period(scope)?
        .select(["r.trigger_id"])
        .add_select(outcome)
        .add_select([db::raw!("COUNT(*)").alias("messages")])
        .group_by(["r.trigger_id"])
        .group_by(outcome)
        .get()
        .await
}

async fn requests_chart(scope: &Scope) -> laravel::Result<Chart> {
    let mut points = Vec::new();
    for stretch in scope.period.stretches()? {
        let day = AssertSqlSafe(local_day("r.created_at", stretch.offset)?);
        let days: Vec<Day> = requests_in_period(scope)?
            .filter(col("r.created_at").ge(stretch.from) & col("r.created_at").lt(stretch.until))
            .select(["r.status"])
            .add_select([
                db::raw!(day.clone()).alias("day"),
                db::raw!("COUNT(*)").alias("requests"),
            ])
            .group_by(["r.status"])
            .group_by([db::raw!(day)])
            .get()
            .await?;
        points.extend(days.into_iter().map(|day| {
            let series = match day.status {
                TriggerRequestStatus::Queued => 0,
                TriggerRequestStatus::Skipped => 1,
                TriggerRequestStatus::Rejected => 2,
            };
            (series, day.day, day.requests)
        }));
    }

    Ok(Chart::stacked(
        "Requests",
        &scope.period,
        &["Sent something", "Nobody to write to", "Rejected"],
        points,
    ))
}

fn comparison(
    triggers: &[Trigger],
    requests: &HashMap<i64, Requests>,
    contacts: &HashMap<i64, i64>,
    results: &HashMap<i64, Tally>,
    prices: &Prices,
) -> Table {
    let mut columns = vec![
        Column::new("Triggered message", Kind::Text),
        Column::new("Requests", Kind::Number),
        Column::new("Rejected requests", Kind::Number),
        Column::new("Skipped people", Kind::Number),
        Column::new("Different contacts", Kind::Number),
        Column::new("Sent", Kind::Number),
        Column::new("Delivered", Kind::Number),
        Column::new("Read", Kind::Number),
        Column::new("Failed", Kind::Number),
    ];
    columns.extend(cost_columns(prices, &["Estimated cost"]));

    let rows = triggers
        .iter()
        .filter_map(|trigger| Some((trigger, requests.get(&trigger.id)?)))
        .map(|(trigger, requests)| {
            let tally = results.get(&trigger.id).copied().unwrap_or_default();
            let mut row = vec![
                Cell::Link {
                    text: trigger.title.clone(),
                    path: format!("/triggers/{}", trigger.id),
                },
                Cell::Number(requests.requests),
                Cell::Number(requests.rejected),
                Cell::Number(requests.skipped),
                Cell::Number(contacts.get(&trigger.id).copied().unwrap_or(0)),
                Cell::Number(tally.sent),
                Cell::Number(tally.delivered),
                Cell::Number(tally.read),
                Cell::Number(tally.failed),
            ];
            row.extend((!prices.is_empty()).then(|| tally.cost_cell()));
            row
        })
        .collect();

    Table {
        key: "triggered-messages",
        title: "All triggered messages",
        empty: "No requests came in during this period.",
        columns,
        rows,
    }
}

async fn reasons(scope: &Scope, triggers: &[Trigger]) -> laravel::Result<Table> {
    let rejected = requests_in_period(scope)?
        .filter(col("r.status").eq(TriggerRequestStatus::Rejected))
        .select(["r.trigger_id", "r.error"])
        .add_select([db::raw!("COUNT(*)").alias("times")])
        .group_by(["r.trigger_id", "r.error"])
        .order_by(db::raw!("COUNT(*)").desc())
        .limit(MAX_REASONS);
    let failed = messages_in_period(scope)?
        .filter(col("m.status").eq(MessageStatus::Failed))
        .select(["r.trigger_id", "m.error"])
        .add_select([db::raw!("COUNT(*)").alias("times")])
        .group_by(["r.trigger_id", "m.error"])
        .order_by(db::raw!("COUNT(*)").desc())
        .limit(MAX_REASONS);

    let mut reasons = Vec::new();
    for (result, query) in [("Request rejected", rejected), ("Message failed", failed)] {
        reasons.extend(query.get::<Reason>().await?.into_iter().map(|reason| (result, reason)));
    }
    reasons.sort_by_key(|(_, reason)| std::cmp::Reverse(reason.times));

    let titles: HashMap<i64, &str> = triggers
        .iter()
        .map(|trigger| (trigger.id, trigger.title.as_str()))
        .collect();

    Ok(Table {
        key: "failures",
        title: "What went wrong",
        empty: "Nothing went wrong in this period.",
        columns: vec![
            Column::new("Triggered message", Kind::Text),
            Column::new("Result", Kind::Text),
            Column::new("Reason", Kind::Text),
            Column::new("Times", Kind::Number),
        ],
        rows: reasons
            .into_iter()
            .map(|(result, reason)| {
                vec![
                    Cell::text(titles.get(&reason.trigger_id).copied().unwrap_or_default()),
                    Cell::text(result),
                    Cell::text(reason.error.unwrap_or_else(|| "No reason given".to_owned())),
                    Cell::Number(reason.times),
                ]
            })
            .collect(),
    })
}
