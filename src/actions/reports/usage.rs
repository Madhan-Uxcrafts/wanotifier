use std::collections::BTreeMap;

use laravel::db::{self, AssertSqlSafe, col};
use laravel::time::civil::Date;

use super::prices::{Prices, category_label};
use super::tally::{Outcome, Tally, cost_columns, cost_note};
use super::{Cell, Chart, Column, Figure, Kind, Report, Scope, Table, local_day};
use crate::models::{Direction, MessageSource, MessageStatus};

#[derive(db::FromRow)]
struct Group {
    day: Date,
    direction: Direction,
    source: Option<MessageSource>,
    status: MessageStatus,
    billable: Option<bool>,
    pricing_category: Option<String>,
    calling_code: Option<String>,
    messages: i64,
}

const SOURCE_LABELS: [&str; MessageSource::ALL.len()] = {
    let mut labels = [""; MessageSource::ALL.len()];
    let mut index = 0;
    while index < labels.len() {
        labels[index] = MessageSource::ALL[index].label();
        index += 1;
    }
    labels
};

pub async fn build(scope: &Scope) -> laravel::Result<Report> {
    let prices = Prices::of(&scope.company).await?;
    let groups = groups(scope).await?;

    let mut total = Tally::default();
    let mut received = 0;
    let mut days: BTreeMap<Date, (Tally, i64)> = scope
        .period
        .days()
        .into_iter()
        .map(|day| (day, <_>::default()))
        .collect();
    let mut sources = [Tally::default(); MessageSource::ALL.len()];
    let mut categories: BTreeMap<(Option<String>, Option<String>), Tally> = BTreeMap::new();
    let mut points = Vec::new();

    for group in groups {
        let (day, day_received) = days.entry(group.day).or_default();
        if group.direction == Direction::Inbound {
            received += group.messages;
            *day_received += group.messages;
            continue;
        }

        let outcome = Outcome {
            status: group.status,
            billable: group.billable,
            pricing_category: group.pricing_category,
            calling_code: group.calling_code,
            messages: group.messages,
        };
        let source = group.source.unwrap_or(MessageSource::AutoReply) as usize;
        total.add(&outcome, &prices);
        day.add(&outcome, &prices);
        sources[source].add(&outcome, &prices);
        if matches!(outcome.status, MessageStatus::Delivered | MessageStatus::Read) {
            categories
                .entry((outcome.pricing_category.clone(), outcome.calling_code.clone()))
                .or_default()
                .add(&outcome, &prices);
        }
        if !matches!(outcome.status, MessageStatus::Queued | MessageStatus::Failed) {
            points.push((source, group.day, outcome.messages));
        }
    }

    let mut figures = total.figures(&prices);
    figures.insert(4, Figure::number("Received", received));
    figures.insert(
        5,
        Figure::number("Paid", total.paid).note(format!("{} free", total.free)),
    );

    Ok(Report {
        figures,
        charts: vec![Chart::stacked("Messages sent", &scope.period, &SOURCE_LABELS, points)],
        tables: vec![
            by_day(&days, &prices),
            by_source(&sources, &prices),
            by_category(&categories, &prices),
        ],
        notes: vec![
            "A message counts on the day it was sent, also when it was delivered or read later. Failed messages \
             aren’t part of “Sent”."
                .to_owned(),
            "Meta charges for delivered messages only, and says whether each one is paid or free. Messages it hasn’t \
             said that about, such as older ones, are in neither column."
                .to_owned(),
            "Deleting a broadcast or a contact also takes its messages out of the reports.".to_owned(),
            cost_note(&prices),
        ],
    })
}

async fn groups(scope: &Scope) -> laravel::Result<Vec<Group>> {
    let mut groups = Vec::new();

    for stretch in scope.period.stretches()? {
        let day = AssertSqlSafe(local_day("reported_at", stretch.offset)?);
        let columns = [
            "direction",
            "source",
            "status",
            "billable",
            "pricing_category",
            "calling_code",
        ];
        groups.extend(
            db::table("messages")
                .filter(col("company_id").eq(scope.company.id))
                .filter(col("reported_at").ge(stretch.from) & col("reported_at").lt(stretch.until))
                .select(columns)
                .add_select([
                    db::raw!(day.clone()).alias("day"),
                    db::raw!("COUNT(*)").alias("messages"),
                ])
                .group_by(columns)
                .group_by([db::raw!(day)])
                .get::<Group>()
                .await?,
        );
    }

    Ok(groups)
}

fn by_day(days: &BTreeMap<Date, (Tally, i64)>, prices: &Prices) -> Table {
    let mut columns = vec![Column::new("Day", Kind::Day)];
    columns.extend(outcome_columns());
    columns.push(Column::new("Received", Kind::Number));
    columns.extend(cost_columns(prices, &["Estimated cost"]));

    let rows = days
        .iter()
        .rev()
        .map(|(day, (tally, received))| {
            let mut row = vec![Cell::Day(*day)];
            row.extend(outcome_cells(tally));
            row.push(Cell::Number(*received));
            row.extend((!prices.is_empty()).then(|| tally.cost_cell()));
            row
        })
        .collect();

    Table {
        key: "by-day",
        title: "By day",
        empty: "There are no days in this period.",
        columns,
        rows,
    }
}

fn by_source(sources: &[Tally], prices: &Prices) -> Table {
    let mut columns = vec![Column::new("Source", Kind::Text)];
    columns.extend(outcome_columns());
    columns.extend(cost_columns(prices, &["Estimated cost"]));

    let rows = SOURCE_LABELS
        .iter()
        .zip(sources)
        .map(|(label, tally)| {
            let mut row = vec![Cell::text(*label)];
            row.extend(outcome_cells(tally));
            row.extend((!prices.is_empty()).then(|| tally.cost_cell()));
            row
        })
        .collect();

    Table {
        key: "by-source",
        title: "By source",
        empty: "Nothing was sent in this period.",
        columns,
        rows,
    }
}

fn by_category(categories: &BTreeMap<(Option<String>, Option<String>), Tally>, prices: &Prices) -> Table {
    let mut columns = vec![
        Column::new("Category", Kind::Text),
        Column::new("Country", Kind::Country),
        Column::new("Delivered", Kind::Number),
        Column::new("Paid", Kind::Number),
        Column::new("Free", Kind::Number),
    ];
    columns.extend(cost_columns(prices, &["Estimated cost"]));

    let rows = categories
        .iter()
        .map(|((category, calling_code), tally)| {
            let mut row = vec![
                Cell::text(category_label(category.as_deref())),
                calling_code.as_deref().map_or(Cell::Empty, Cell::text),
                Cell::Number(tally.delivered),
                Cell::Number(tally.paid),
                Cell::Number(tally.free),
            ];
            row.extend((!prices.is_empty()).then(|| tally.cost_cell()));
            row
        })
        .collect();

    Table {
        key: "by-category",
        title: "Delivered, by Meta’s category and country",
        empty: "Nothing was delivered in this period.",
        columns,
        rows,
    }
}

fn outcome_columns() -> impl Iterator<Item = Column> {
    ["Sent", "Delivered", "Read", "Failed", "Paid", "Free"]
        .into_iter()
        .map(|label| Column::new(label, Kind::Number))
}

fn outcome_cells(tally: &Tally) -> impl Iterator<Item = Cell> {
    [
        tally.sent,
        tally.delivered,
        tally.read,
        tally.failed,
        tally.paid,
        tally.free,
    ]
    .into_iter()
    .map(Cell::Number)
}
