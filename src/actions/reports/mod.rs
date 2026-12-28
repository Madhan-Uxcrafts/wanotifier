use laravel::db;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::actions::replies;
use crate::models::Company;

mod auto_replies;
mod broadcasts;
mod period;
pub mod prices;
mod tally;
mod templates;
mod triggers;
mod usage;

pub use period::Period;

/// A report on the Reports page. To add one, name it here and write the function that builds it: its page, its charts
/// and its CSV files follow from the `Report` it returns.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "kebab-case")]
pub enum ReportName {
    Usage,
    Templates,
    Broadcasts,
    AutoReplies,
    TriggeredMessages,
}

/// A page elsewhere in the app that shows results of its own, which the Reports page links to.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct ResultsPage {
    pub title: &'static str,
    pub description: &'static str,
    /// The path within the company, such as `/campaigns`.
    pub path: &'static str,
}

/// Add a line here to link another results page from the Reports page.
pub const RESULTS_PAGES: &[ResultsPage] = &[
    ResultsPage {
        title: "Team performance",
        description: "Who answers how many chats, and how fast.",
        path: "/reports/team",
    },
    ResultsPage {
        title: "Sequences",
        description: "How many people are in each sequence, and what became of each message.",
        path: "/sequences",
    },
    ResultsPage {
        title: "Automations",
        description: "How often greetings, out-of-office messages and slow replies went out.",
        path: "/automations",
    },
    ResultsPage {
        title: "Chatbots",
        description: "How many conversations each chatbot had, and where people stop answering.",
        path: "/chatbots",
    },
];

impl ReportName {
    pub const ALL: [ReportName; 5] = [
        ReportName::Usage,
        ReportName::Templates,
        ReportName::Broadcasts,
        ReportName::AutoReplies,
        ReportName::TriggeredMessages,
    ];

    pub fn title(self) -> &'static str {
        match self {
            ReportName::Usage => "Usage and cost",
            ReportName::Templates => "Templates",
            ReportName::Broadcasts => "Broadcasts",
            ReportName::AutoReplies => "Auto-replies",
            ReportName::TriggeredMessages => "Triggered messages",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ReportName::Usage => "What you sent and received each day, where it came from, and what Meta charges for.",
            ReportName::Templates => "How each template does: delivery, reads, replies, button presses and failures.",
            ReportName::Broadcasts => "Your broadcasts next to each other, with the replies they brought in.",
            ReportName::AutoReplies => "How often each auto-reply ran, for how many people, and what went wrong.",
            ReportName::TriggeredMessages => "The requests other systems made, and what became of their messages.",
        }
    }

    /// Whether the report lets someone choose how long to wait for replies.
    pub fn counts_replies(self) -> bool {
        matches!(self, ReportName::Templates | ReportName::Broadcasts)
    }

    pub async fn build(self, scope: &Scope) -> laravel::Result<Report> {
        match self {
            ReportName::Usage => usage::build(scope).await,
            ReportName::Templates => templates::build(scope).await,
            ReportName::Broadcasts => broadcasts::build(scope).await,
            ReportName::AutoReplies => auto_replies::build(scope).await,
            ReportName::TriggeredMessages => triggers::build(scope).await,
        }
    }
}

/// What a report covers. Every query must be limited to `company`.
pub struct Scope {
    pub company: Company,
    pub period: Period,
    /// How many days after a message a reply still counts, at most `replies::MAX_DAYS`.
    pub reply_days: i64,
}

impl Scope {
    fn reply_seconds(&self) -> i64 {
        self.reply_days.clamp(1, replies::MAX_DAYS) * 24 * 60 * 60
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub figures: Vec<Figure>,
    pub charts: Vec<Chart>,
    pub tables: Vec<Table>,
    /// How the numbers are counted, for whoever reads them.
    pub notes: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Figure {
    label: &'static str,
    kind: Kind,
    value: Cell,
    note: Option<String>,
}

impl Figure {
    fn number(label: &'static str, value: i64) -> Self {
        Figure {
            label,
            kind: Kind::Number,
            value: Cell::Number(value),
            note: None,
        }
    }

    fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Chart {
    /// Columns stacked per day, or per week in a long period.
    Stacked {
        title: &'static str,
        /// The first day of each column.
        days: Vec<Date>,
        weekly: bool,
        series: Vec<Series>,
    },
    /// Percentages of a few things next to each other.
    Comparison {
        title: &'static str,
        labels: Vec<String>,
        series: Vec<Series>,
    },
}

#[derive(Debug, Serialize)]
pub struct Series {
    label: &'static str,
    /// Which of the chart colors it has, also when the series before it have nothing to show.
    color: usize,
    values: Vec<Option<f64>>,
}

impl Chart {
    /// Adds up daily numbers. `points` holds the index of a series, the day and the number.
    fn stacked(
        title: &'static str,
        period: &Period,
        labels: &[&'static str],
        points: impl IntoIterator<Item = (usize, Date, i64)>,
    ) -> Self {
        let columns = period.columns();
        let mut series: Vec<Vec<i64>> = vec![vec![0; columns.days.len()]; labels.len()];
        for (index, day, number) in points {
            series[index][columns.position(day)] += number;
        }

        Chart::Stacked {
            title,
            weekly: columns.weekly,
            days: columns.days,
            series: labels
                .iter()
                .zip(series)
                .enumerate()
                .filter(|(_, (_, values))| values.iter().any(|value| *value != 0))
                .map(|(color, (label, values))| Series {
                    label,
                    color,
                    values: values.into_iter().map(|value| Some(value as f64)).collect(),
                })
                .collect(),
        }
    }
}

/// One table on the page and one CSV file.
#[derive(Debug, Serialize)]
pub struct Table {
    /// Names the table in the address of its CSV file.
    pub key: &'static str,
    pub title: &'static str,
    /// What to say when there are no rows.
    pub empty: &'static str,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
}

#[derive(Debug, Serialize)]
pub struct Column {
    pub label: &'static str,
    pub kind: Kind,
}

impl Column {
    fn new(label: &'static str, kind: Kind) -> Self {
        Column { label, kind }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Text,
    Number,
    Percent,
    /// An estimate in the company's currency.
    Money,
    Day,
    Country,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Cell {
    Text(String),
    Number(i64),
    Percent(f64),
    /// Millionths of the currency.
    Money(i64),
    Day(Date),
    /// `path` is within the company.
    Link {
        text: String,
        path: String,
    },
    Empty,
}

impl Cell {
    fn text(text: impl Into<String>) -> Self {
        Cell::Text(text.into())
    }

    fn percent(part: i64, whole: i64) -> Self {
        percent(part, whole).map_or(Cell::Empty, Cell::Percent)
    }
}

/// To one decimal, or `None` of nothing.
fn percent(part: i64, whole: i64) -> Option<f64> {
    (whole > 0).then(|| (part as f64 / whole as f64 * 1000.0).round() / 10.0)
}

/// The day in the company's timezone, for a part of the period in which its clocks are `offset` seconds from UTC.
fn local_day(column: &'static str, offset: i32) -> laravel::Result<String> {
    Ok(match db::default_connection()?.driver() {
        db::Driver::Postgres => format!("CAST({column} + INTERVAL '{offset} seconds' AS date)"),
        _ => format!("date({column}, '{offset:+} seconds')"),
    })
}
