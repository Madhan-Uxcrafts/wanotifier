use std::collections::HashMap;

use laravel::db::{self, col};

use super::prices::Prices;
use super::tally::{OUTCOME, Outcome, Tally, cost_columns, cost_note};
use super::templates::days;
use super::{Cell, Chart, Column, Figure, Kind, Report, Scope, Series, Table, percent};
use crate::models::{Campaign, MessageStatus};

const MAX_COMPARED: usize = 8;

#[derive(db::FromRow)]
struct Group {
    campaign_id: i64,
    status: MessageStatus,
    billable: Option<bool>,
    pricing_category: Option<String>,
    calling_code: Option<String>,
    messages: i64,
    replies: i64,
}

#[derive(Clone, Copy, Default)]
struct Outcomes {
    tally: Tally,
    replies: i64,
}

pub async fn build(scope: &Scope) -> laravel::Result<Report> {
    let prices = Prices::of(&scope.company).await?;
    let campaigns = scope
        .company
        .campaigns()
        .with(Campaign::message_template)
        .filter(Campaign::launched_at.ge(scope.period.starts_at()?) & Campaign::launched_at.lt(scope.period.ends_at()?))
        .order_by(Campaign::launched_at.desc())
        .order_by(Campaign::id.desc())
        .get()
        .await?;

    let mut total = Tally::default();
    let mut replies = 0;
    let mut results: HashMap<i64, Outcomes> = HashMap::new();
    for group in groups(scope).await? {
        let outcome = Outcome {
            status: group.status,
            billable: group.billable,
            pricing_category: group.pricing_category,
            calling_code: group.calling_code,
            messages: group.messages,
        };
        let result = results.entry(group.campaign_id).or_default();
        result.tally.add(&outcome, &prices);
        result.replies += group.replies;
        total.add(&outcome, &prices);
        replies += group.replies;
    }

    let rows: Vec<(&Campaign, Outcomes)> = campaigns
        .iter()
        .map(|campaign| (campaign, results.get(&campaign.id).copied().unwrap_or_default()))
        .collect();
    let mut figures = total.figures(&prices);
    figures.insert(4, Figure::number("Replies", replies));

    Ok(Report {
        figures,
        charts: comparison_chart(&rows),
        tables: vec![comparison(scope, &rows, &prices)],
        notes: vec![
            "This lists the broadcasts that started in the period, with everything that happened to their messages \
             since. Percentages are of the messages that were sent."
                .to_owned(),
            format!(
                "Replies are contacts who wrote back within {}, before they got another template.",
                days(scope.reply_days)
            ),
            cost_note(&prices),
        ],
    })
}

async fn groups(scope: &Scope) -> laravel::Result<Vec<Group>> {
    let seconds = scope.reply_seconds();
    let launched = db::table("campaigns")
        .select(["id"])
        .filter(col("company_id").eq(scope.company.id))
        .filter(col("launched_at").ge(scope.period.starts_at()?) & col("launched_at").lt(scope.period.ends_at()?));

    db::table("messages")
        .filter(col("campaign_id").is_in(launched))
        .select(["campaign_id"])
        .add_select(OUTCOME)
        .add_select([
            db::raw!("COUNT(*)").alias("messages"),
            db::raw!("COUNT(CASE WHEN replied_after_seconds <= {seconds} THEN 1 END)").alias("replies"),
        ])
        .group_by(["campaign_id"])
        .group_by(OUTCOME)
        .get()
        .await
}

fn comparison_chart(rows: &[(&Campaign, Outcomes)]) -> Vec<Chart> {
    let compared = &rows[..rows.len().min(MAX_COMPARED)];
    if compared.len() < 2 {
        return Vec::new();
    }

    let series = |color, label, count: fn(&Outcomes) -> i64| Series {
        label,
        color,
        values: compared
            .iter()
            .map(|(_, result)| percent(count(result), result.tally.sent))
            .collect(),
    };

    vec![Chart::Comparison {
        title: "Latest broadcasts",
        labels: compared.iter().map(|(campaign, _)| campaign.title.clone()).collect(),
        series: vec![
            series(0, "Delivered", |result| result.tally.delivered),
            series(1, "Read", |result| result.tally.read),
            series(2, "Replied", |result| result.replies),
        ],
    }]
}

fn comparison(scope: &Scope, rows: &[(&Campaign, Outcomes)], prices: &Prices) -> Table {
    let mut columns = vec![
        Column::new("Broadcast", Kind::Text),
        Column::new("Started", Kind::Text),
        Column::new("Template", Kind::Text),
        Column::new("Recipients", Kind::Number),
        Column::new("Sent", Kind::Number),
        Column::new("Delivered", Kind::Number),
        Column::new("Delivered %", Kind::Percent),
        Column::new("Read", Kind::Number),
        Column::new("Read %", Kind::Percent),
        Column::new("Replies", Kind::Number),
        Column::new("Replies %", Kind::Percent),
        Column::new("Failed", Kind::Number),
    ];
    columns.extend(cost_columns(prices, &["Estimated cost"]));

    let rows = rows
        .iter()
        .map(|(campaign, Outcomes { tally, replies })| {
            let mut row = vec![
                Cell::Link {
                    text: campaign.title.clone(),
                    path: format!("/campaigns/{}", campaign.id),
                },
                campaign
                    .launched_at
                    .map_or(Cell::Empty, |at| Cell::Text(scope.period.local(at))),
                Cell::text(&campaign.message_template.name),
                Cell::Number(tally.total()),
                Cell::Number(tally.sent),
                Cell::Number(tally.delivered),
                Cell::percent(tally.delivered, tally.sent),
                Cell::Number(tally.read),
                Cell::percent(tally.read, tally.sent),
                Cell::Number(*replies),
                Cell::percent(*replies, tally.sent),
                Cell::Number(tally.failed),
            ];
            row.extend((!prices.is_empty()).then(|| tally.cost_cell()));
            row
        })
        .collect();

    Table {
        key: "broadcasts",
        title: "All broadcasts",
        empty: "No broadcasts started in this period.",
        columns,
        rows,
    }
}
