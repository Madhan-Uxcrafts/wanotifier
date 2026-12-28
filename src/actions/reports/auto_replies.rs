use std::collections::HashMap;

use laravel::db::{self, AssertSqlSafe, Builder, col};
use laravel::time::civil::Date;

use super::prices::Prices;
use super::tally::{Outcome, Tally, cost_columns, cost_note};
use super::{Cell, Chart, Column, Figure, Kind, Report, Scope, Table, local_day};
use crate::models::{AutoReply, MessageStatus};

const MAX_REASONS: u64 = 100;

#[derive(Default, db::FromRow)]
struct Runs {
    runs: i64,
    contacts: i64,
    unanswered: i64,
}

#[derive(db::FromRow)]
struct RunsOf {
    auto_reply_id: i64,
    runs: i64,
    contacts: i64,
    unanswered: i64,
}

#[derive(db::FromRow)]
struct Day {
    day: Date,
    runs: i64,
    unanswered: i64,
}

#[derive(db::FromRow)]
struct Answers {
    auto_reply_id: i64,
    status: MessageStatus,
    billable: Option<bool>,
    pricing_category: Option<String>,
    calling_code: Option<String>,
    messages: i64,
}

#[derive(db::FromRow)]
struct Reason {
    auto_reply_id: i64,
    error: Option<String>,
    runs: i64,
}

pub async fn build(scope: &Scope) -> laravel::Result<Report> {
    let prices = Prices::of(&scope.company).await?;
    let auto_replies = scope.company.auto_replies().order_by(AutoReply::id).get().await?;

    let total: Runs = runs_in_period(scope)?
        .select(counts())
        .first()
        .await?
        .unwrap_or_default();
    let runs: HashMap<i64, RunsOf> = runs_in_period(scope)?
        .select(["r.auto_reply_id"])
        .add_select(counts())
        .group_by(["r.auto_reply_id"])
        .get::<RunsOf>()
        .await?
        .into_iter()
        .map(|runs| (runs.auto_reply_id, runs))
        .collect();

    let mut answers: HashMap<i64, Tally> = HashMap::new();
    let mut all_answers = Tally::default();
    for group in answers_in_period(scope).await? {
        let outcome = Outcome {
            status: group.status,
            billable: group.billable,
            pricing_category: group.pricing_category,
            calling_code: group.calling_code,
            messages: group.messages,
        };
        answers.entry(group.auto_reply_id).or_default().add(&outcome, &prices);
        all_answers.add(&outcome, &prices);
    }

    let mut figures = vec![
        Figure::number("Times they ran", total.runs),
        Figure::number("Different contacts", total.contacts),
        Figure::number("Not answered", total.unanswered),
    ];
    figures.extend(all_answers.figures(&prices));

    Ok(Report {
        figures,
        charts: vec![runs_chart(scope).await?],
        tables: vec![
            comparison(&auto_replies, &runs, &answers, &prices),
            reasons(scope, &auto_replies).await?,
        ],
        notes: vec![
            "“Not answered” means that the auto-reply matched, but had nothing it could send. “Failed” means that \
             WhatsApp didn’t take or deliver the answer."
                .to_owned(),
            cost_note(&prices),
        ],
    })
}

fn runs_in_period(scope: &Scope) -> laravel::Result<Builder> {
    Ok(db::table("auto_reply_runs as r")
        .filter(col("r.company_id").eq(scope.company.id))
        .filter(col("r.created_at").ge(scope.period.starts_at()?) & col("r.created_at").lt(scope.period.ends_at()?)))
}

fn counts() -> [db::Selection; 3] {
    [
        db::raw!("COUNT(*)").alias("runs"),
        db::raw!("COUNT(DISTINCT r.contact_id)").alias("contacts"),
        db::raw!("COUNT(r.error)").alias("unanswered"),
    ]
}

async fn answers_in_period(scope: &Scope) -> laravel::Result<Vec<Answers>> {
    let outcome = ["m.status", "m.billable", "m.pricing_category", "m.calling_code"];

    runs_in_period(scope)?
        .join("messages as m", col("m.id").eq(col("r.message_id")))
        .select(["r.auto_reply_id"])
        .add_select(outcome)
        .add_select([db::raw!("COUNT(*)").alias("messages")])
        .group_by(["r.auto_reply_id"])
        .group_by(outcome)
        .get()
        .await
}

async fn runs_chart(scope: &Scope) -> laravel::Result<Chart> {
    let mut points = Vec::new();
    for stretch in scope.period.stretches()? {
        let day = AssertSqlSafe(local_day("created_at", stretch.offset)?);
        let days: Vec<Day> = db::table("auto_reply_runs")
            .filter(col("company_id").eq(scope.company.id))
            .filter(col("created_at").ge(stretch.from) & col("created_at").lt(stretch.until))
            .select([
                db::raw!(day.clone()).alias("day"),
                db::raw!("COUNT(*)").alias("runs"),
                db::raw!("COUNT(error)").alias("unanswered"),
            ])
            .group_by([db::raw!(day)])
            .get()
            .await?;
        for day in days {
            points.push((0, day.day, day.runs - day.unanswered));
            points.push((1, day.day, day.unanswered));
        }
    }

    Ok(Chart::stacked(
        "Times they ran",
        &scope.period,
        &["Answered", "Not answered"],
        points,
    ))
}

fn comparison(
    auto_replies: &[AutoReply],
    runs: &HashMap<i64, RunsOf>,
    answers: &HashMap<i64, Tally>,
    prices: &Prices,
) -> Table {
    let mut columns = vec![
        Column::new("Auto-reply", Kind::Text),
        Column::new("Runs", Kind::Number),
        Column::new("Different contacts", Kind::Number),
        Column::new("Not answered", Kind::Number),
        Column::new("Sent", Kind::Number),
        Column::new("Delivered", Kind::Number),
        Column::new("Read", Kind::Number),
        Column::new("Failed", Kind::Number),
    ];
    columns.extend(cost_columns(prices, &["Estimated cost"]));

    let rows = auto_replies
        .iter()
        .filter_map(|auto_reply| Some((auto_reply, runs.get(&auto_reply.id)?)))
        .map(|(auto_reply, runs)| {
            let tally = answers.get(&auto_reply.id).copied().unwrap_or_default();
            let mut row = vec![
                Cell::Link {
                    text: auto_reply.keywords.join(", "),
                    path: format!("/auto-replies/{}", auto_reply.id),
                },
                Cell::Number(runs.runs),
                Cell::Number(runs.contacts),
                Cell::Number(runs.unanswered),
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
        key: "auto-replies",
        title: "All auto-replies",
        empty: "No auto-replies ran in this period.",
        columns,
        rows,
    }
}

async fn reasons(scope: &Scope, auto_replies: &[AutoReply]) -> laravel::Result<Table> {
    let unanswered = runs_in_period(scope)?
        .filter(col("r.error").is_not_null())
        .select(["r.auto_reply_id", "r.error"])
        .add_select([db::raw!("COUNT(*)").alias("runs")])
        .group_by(["r.auto_reply_id", "r.error"])
        .order_by(db::raw!("COUNT(*)").desc())
        .limit(MAX_REASONS);
    let failed = runs_in_period(scope)?
        .join("messages as m", col("m.id").eq(col("r.message_id")))
        .filter(col("m.status").eq(MessageStatus::Failed))
        .select(["r.auto_reply_id", "m.error"])
        .add_select([db::raw!("COUNT(*)").alias("runs")])
        .group_by(["r.auto_reply_id", "m.error"])
        .order_by(db::raw!("COUNT(*)").desc())
        .limit(MAX_REASONS);

    let mut reasons = Vec::new();
    for (result, query) in [("Not answered", unanswered), ("Failed", failed)] {
        reasons.extend(query.get::<Reason>().await?.into_iter().map(|reason| (result, reason)));
    }
    reasons.sort_by_key(|(_, reason)| std::cmp::Reverse(reason.runs));

    let names: HashMap<i64, String> = auto_replies
        .iter()
        .map(|auto_reply| (auto_reply.id, auto_reply.keywords.join(", ")))
        .collect();

    Ok(Table {
        key: "failures",
        title: "What went wrong",
        empty: "Nothing went wrong in this period.",
        columns: vec![
            Column::new("Auto-reply", Kind::Text),
            Column::new("Result", Kind::Text),
            Column::new("Reason", Kind::Text),
            Column::new("Times", Kind::Number),
        ],
        rows: reasons
            .into_iter()
            .map(|(result, reason)| {
                vec![
                    Cell::text(names.get(&reason.auto_reply_id).cloned().unwrap_or_default()),
                    Cell::text(result),
                    Cell::text(reason.error.unwrap_or_else(|| "No reason given".to_owned())),
                    Cell::Number(reason.runs),
                ]
            })
            .collect(),
    })
}
