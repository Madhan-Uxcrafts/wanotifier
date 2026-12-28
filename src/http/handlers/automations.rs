use std::collections::HashMap;

use laravel::db::{self, Json, col};
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::conversations::media_in;
use crate::models::{Automation, AutomationKind, AutomationRun, Company, MediaFile, MessageContent, OfficeHours};

/// Whatever the automation being edited doesn't use is ignored.
#[laravel::input]
#[validate(authenticated)]
pub struct AutomationForm {
    #[serde(default)]
    active: bool,
    content: Option<MessageContent>,
    #[serde(default)]
    #[validate(max_items(50), each(max_length(100)))]
    keywords: Vec<String>,
    #[validate(min_value(1), max_value(365))]
    quiet_days: Option<i32>,
    // WhatsApp only allows an answer within 24 hours, so a longer wait would never send anything...
    #[validate(min_value(1), max_value(1380))]
    wait_minutes: Option<i32>,
    #[serde(default)]
    during_office_hours: bool,
    office_hours: Option<OfficeHours>,
}

pub async fn index(company: Company) -> laravel::Result<Page> {
    let mut automations = Vec::new();
    for kind in AutomationKind::ALL {
        automations.push(Automation::of(company.id, kind).await?);
    }

    let mut run_counts = HashMap::new();
    let mut contact_counts = HashMap::new();
    for (id, runs, contacts) in db::table("automation_runs")
        .filter(col("company_id").eq(company.id))
        .group_by(["automation_id"])
        .select((
            "automation_id",
            col("*").count().alias("runs"),
            col("contact_id").count_distinct().alias("contacts"),
        ))
        .get::<(i64, i64, i64)>()
        .await?
    {
        run_counts.insert(id, runs);
        contact_counts.insert(id, contacts);
    }

    Ok(inertia::render(
        "Automations/Index",
        props! { automations, run_counts, contact_counts, timezone => company.timezone },
    ))
}

pub async fn show(company: Company, automation: Automation) -> laravel::Result<Page> {
    let runs = automation
        .runs()
        .with((AutomationRun::contact, AutomationRun::message))
        .order_by(AutomationRun::id.desc())
        .paginate(50)
        .await?;
    let contacts: i64 = db::table("automation_runs")
        .filter(col("company_id").eq(company.id))
        .filter(col("automation_id").eq(automation.id))
        .value(col("contact_id").count_distinct())
        .await?
        .unwrap_or(0);

    Ok(inertia::render(
        "Automations/Show",
        props! { automation, runs, contacts },
    ))
}

pub async fn edit(company: Company, automation: Automation) -> laravel::Result<Page> {
    let media_ids = automation
        .content
        .iter()
        .filter_map(|content| Some(content.media()?.0))
        .collect();
    let media: Vec<MediaFile> = media_in(company.id, media_ids).await?;

    Ok(inertia::render(
        "Automations/Edit",
        props! { automation, media, timezone => company.timezone },
    ))
}

pub async fn update(
    company: Company,
    mut automation: Automation,
    Valid(input): Valid<AutomationForm>,
) -> laravel::Result<Redirect> {
    let kind = automation.kind;
    let mut keywords = automation.keywords.to_vec();
    let mut office_hours = automation.office_hours.clone();

    if kind.has_keywords() {
        keywords = checked_keywords(&company, kind, &input.keywords).await?;
    }
    if kind == AutomationKind::SlowReply && input.wait_minutes.is_none() {
        invalid!(wait_minutes => "Choose how long people wait before this is sent.");
    }
    if kind == AutomationKind::OutOfOffice {
        let Some(hours) = input.office_hours.map(OfficeHours::normalized) else {
            invalid!(office_hours => "Add your office hours.");
        };
        hours.validate()?;
        office_hours = Some(hours);
    }

    let content = checked_content(&company, input.content, input.active).await?;
    let active_since = input
        .active
        .then(|| automation.active_since.unwrap_or_else(|| laravel::now().timestamp()));

    update!(automation {
        active_since: active_since,
        content: content,
        keywords: Json(keywords),
        quiet_days: input.quiet_days.filter(|_| kind == AutomationKind::Greeting),
        wait_minutes: input.wait_minutes.filter(|_| kind == AutomationKind::SlowReply),
        during_office_hours: input.during_office_hours,
        office_hours: office_hours,
    })
    .await?;

    inertia::flash("success", "Automation saved.")?;

    Ok(redirect!(index, &company))
}

/// The message may stay empty for as long as nothing sends it.
async fn checked_content(
    company: &Company,
    content: Option<MessageContent>,
    active: bool,
) -> laravel::Result<Option<MessageContent>> {
    let content = content
        .map(MessageContent::normalized)
        .filter(|content| active || *content != MessageContent::text(""));

    match &content {
        Some(content) => content.validate(company.id, "content").await?,
        None if active => invalid!(content => "Choose what to send."),
        None => {}
    }

    Ok(content)
}

async fn checked_keywords(
    company: &Company,
    kind: AutomationKind,
    keywords: &[String],
) -> laravel::Result<Vec<String>> {
    let mut distinct: Vec<String> = Vec::new();
    for keyword in keywords.iter().map(|keyword| keyword.trim()) {
        let is_known = distinct
            .iter()
            .any(|known| Automation::comparable(known) == Automation::comparable(keyword));
        if !keyword.is_empty() && !is_known {
            distinct.push(keyword.to_owned());
        }
    }

    if kind == AutomationKind::OptOut && distinct.is_empty() {
        invalid!(keywords => "Keep at least one word, so that people can always unsubscribe.");
    }

    let (other, effect) = match kind {
        AutomationKind::OptOut => (AutomationKind::OptIn, "re-subscribes"),
        _ => (AutomationKind::OptOut, "unsubscribes"),
    };
    let other = Automation::of(company.id, other).await?;
    if let Some(taken) = distinct.iter().find(|keyword| other.is_keyword(keyword)) {
        invalid!(keywords => format!("“{taken}” already {effect} people, so it can't do the opposite as well."));
    }

    Ok(distinct)
}
