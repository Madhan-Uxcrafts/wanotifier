use std::collections::{BTreeMap, HashMap};

use laravel::db::{self, Builder, col};

use super::prices::{Prices, category_label};
use super::tally::{OUTCOME, Outcome, Tally, cost_columns, cost_note};
use super::{Cell, Column, Figure, Kind, Report, Scope, Table};
use crate::models::{ButtonKind, Direction, MessageStatus, MessageTemplate, TemplateCategory};

const MAX_REASONS: u64 = 100;

#[derive(db::FromRow)]
struct Group {
    message_template_id: i64,
    status: MessageStatus,
    billable: Option<bool>,
    pricing_category: Option<String>,
    calling_code: Option<String>,
    messages: i64,
    replies: i64,
}

#[derive(db::FromRow)]
struct Failures {
    message_template_id: i64,
    error: Option<String>,
    messages: i64,
}

#[derive(db::FromRow)]
struct Presses {
    message_template_id: i64,
    button: String,
    contacts: i64,
}

#[derive(Default)]
struct Outcomes {
    tally: Tally,
    replies: i64,
}

pub async fn build(scope: &Scope) -> laravel::Result<Report> {
    let prices = Prices::of(&scope.company).await?;
    let templates = scope
        .company
        .message_templates()
        .order_by(MessageTemplate::name)
        .get()
        .await?;
    let presses = presses(scope).await?;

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
        let result = results.entry(group.message_template_id).or_default();
        result.tally.add(&outcome, &prices);
        result.replies += group.replies;
        total.add(&outcome, &prices);
        replies += group.replies;
    }

    let used: Vec<&MessageTemplate> = templates
        .iter()
        .filter(|template| results.contains_key(&template.id))
        .collect();
    let mut figures = total.figures(&prices);
    figures.insert(4, Figure::number("Replies", replies));

    Ok(Report {
        figures,
        charts: Vec::new(),
        tables: vec![
            comparison(&used, &results, &presses, &prices),
            buttons(&used, &results, &presses),
            failures(scope, &templates).await?,
        ],
        notes: vec![
            format!(
                "Replies are contacts who wrote back within {}. A reply counts for the last template they got before it.",
                days(scope.reply_days)
            ),
            "A contact who types the exact text of a reply button counts as pressing it. WhatsApp doesn’t report \
             presses on website and phone buttons."
                .to_owned(),
            "Templates that were deleted here aren’t listed.".to_owned(),
            cost_note(&prices),
        ],
    })
}

pub(super) fn days(days: i64) -> String {
    if days == 1 {
        "1 day".to_owned()
    } else {
        format!("{days} days")
    }
}

fn sent_in_period(scope: &Scope) -> laravel::Result<Builder> {
    Ok(db::table("messages as m")
        .filter(col("m.company_id").eq(scope.company.id))
        .filter(col("m.reported_at").ge(scope.period.starts_at()?) & col("m.reported_at").lt(scope.period.ends_at()?))
        .filter(col("m.direction").eq(Direction::Outbound) & col("m.message_template_id").is_not_null()))
}

async fn groups(scope: &Scope) -> laravel::Result<Vec<Group>> {
    let seconds = scope.reply_seconds();

    sent_in_period(scope)?
        .select(["message_template_id"])
        .add_select(OUTCOME)
        .add_select([
            db::raw!("COUNT(*)").alias("messages"),
            db::raw!("COUNT(CASE WHEN replied_after_seconds <= {seconds} THEN 1 END)").alias("replies"),
        ])
        .group_by(["message_template_id"])
        .group_by(OUTCOME)
        .get()
        .await
}

/// How many contacts pressed each button.
async fn presses(scope: &Scope) -> laravel::Result<BTreeMap<(i64, String), i64>> {
    let presses: Vec<Presses> = sent_in_period(scope)?
        .join("button_presses as p", col("p.message_id").eq(col("m.id")))
        .filter(col("p.company_id").eq(scope.company.id) & col("p.created_at").ge(scope.period.starts_at()?))
        .select(["m.message_template_id", "p.button"])
        .add_select([db::raw!("COUNT(DISTINCT m.contact_id)").alias("contacts")])
        .group_by(["m.message_template_id", "p.button"])
        .get()
        .await?;

    Ok(presses
        .into_iter()
        .map(|press| ((press.message_template_id, press.button), press.contacts))
        .collect())
}

fn comparison(
    templates: &[&MessageTemplate],
    results: &HashMap<i64, Outcomes>,
    presses: &BTreeMap<(i64, String), i64>,
    prices: &Prices,
) -> Table {
    let mut columns = vec![
        Column::new("Template", Kind::Text),
        Column::new("Category", Kind::Text),
        Column::new("Sent", Kind::Number),
        Column::new("Delivered", Kind::Number),
        Column::new("Delivered %", Kind::Percent),
        Column::new("Read", Kind::Number),
        Column::new("Read %", Kind::Percent),
        Column::new("Replies", Kind::Number),
        Column::new("Button presses", Kind::Number),
        Column::new("Failed", Kind::Number),
    ];
    columns.extend(cost_columns(
        prices,
        &["Estimated cost", "Estimated cost per delivered"],
    ));

    let rows = templates
        .iter()
        .map(|template| {
            let Outcomes { tally, replies } = &results[&template.id];
            let pressed = presses
                .iter()
                .filter(|((id, _), _)| *id == template.id)
                .map(|(_, contacts)| contacts)
                .sum();
            let category = match template.category {
                TemplateCategory::Marketing => "marketing",
                TemplateCategory::Utility => "utility",
                TemplateCategory::Authentication => "authentication",
            };
            let mut row = vec![
                Cell::text(&template.name),
                Cell::text(category_label(Some(category))),
                Cell::Number(tally.sent),
                Cell::Number(tally.delivered),
                Cell::percent(tally.delivered, tally.sent),
                Cell::Number(tally.read),
                Cell::percent(tally.read, tally.sent),
                Cell::Number(*replies),
                Cell::Number(pressed),
                Cell::Number(tally.failed),
            ];
            if !prices.is_empty() {
                row.extend([tally.cost_cell(), tally.cost_per_delivered_cell()]);
            }
            row
        })
        .collect();

    Table {
        key: "templates",
        title: "All templates",
        empty: "No templates were sent in this period.",
        columns,
        rows,
    }
}

fn buttons(
    templates: &[&MessageTemplate],
    results: &HashMap<i64, Outcomes>,
    presses: &BTreeMap<(i64, String), i64>,
) -> Table {
    let mut rows = Vec::new();
    for template in templates {
        // Buttons nobody pressed, and pressed ones that the template no longer has...
        let mut pressed: BTreeMap<&str, i64> = template
            .buttons
            .iter()
            .filter(|button| button.kind == ButtonKind::QuickReply)
            .map(|button| (button.text.as_str(), 0))
            .collect();
        pressed.extend(
            presses
                .iter()
                .filter(|((id, _), _)| *id == template.id)
                .map(|((_, button), contacts)| (button.as_str(), *contacts)),
        );

        let delivered = results[&template.id].tally.delivered;
        rows.extend(pressed.into_iter().map(|(button, contacts)| {
            vec![
                Cell::text(&template.name),
                Cell::text(button),
                Cell::Number(contacts),
                Cell::percent(contacts, delivered),
            ]
        }));
    }

    Table {
        key: "buttons",
        title: "Reply buttons",
        empty: "None of the templates sent in this period has reply buttons.",
        columns: vec![
            Column::new("Template", Kind::Text),
            Column::new("Button", Kind::Text),
            Column::new("Contacts who pressed it", Kind::Number),
            Column::new("Of delivered %", Kind::Percent),
        ],
        rows,
    }
}

async fn failures(scope: &Scope, templates: &[MessageTemplate]) -> laravel::Result<Table> {
    let names: HashMap<i64, &str> = templates
        .iter()
        .map(|template| (template.id, template.name.as_str()))
        .collect();
    let failures: Vec<Failures> = sent_in_period(scope)?
        .filter(col("m.status").eq(MessageStatus::Failed))
        .select(["message_template_id", "error"])
        .add_select([db::raw!("COUNT(*)").alias("messages")])
        .group_by(["message_template_id", "error"])
        .order_by(db::raw!("COUNT(*)").desc())
        .order_by("message_template_id")
        .limit(MAX_REASONS)
        .get()
        .await?;

    Ok(Table {
        key: "failures",
        title: "Most common reasons for failure",
        empty: "No template messages failed in this period.",
        columns: vec![
            Column::new("Template", Kind::Text),
            Column::new("Reason", Kind::Text),
            Column::new("Messages", Kind::Number),
        ],
        rows: failures
            .into_iter()
            .map(|failure| {
                vec![
                    Cell::text(names.get(&failure.message_template_id).copied().unwrap_or_default()),
                    Cell::text(failure.error.unwrap_or_else(|| "No reason given".to_owned())),
                    Cell::Number(failure.messages),
                ]
            })
            .collect(),
    })
}
