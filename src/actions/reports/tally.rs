use laravel::db;

use super::prices::Prices;
use super::{Cell, Column, Figure, Kind};
use crate::models::MessageStatus;

/// The columns every query on messages groups by to fill a `Tally`.
pub const OUTCOME: [&str; 4] = ["status", "billable", "pricing_category", "calling_code"];

/// How many outgoing messages ended the same way.
#[derive(Debug, db::FromRow)]
pub struct Outcome {
    pub status: MessageStatus,
    pub billable: Option<bool>,
    pub pricing_category: Option<String>,
    pub calling_code: Option<String>,
    pub messages: i64,
}

/// Outgoing messages added up. Every message is either queued, sent or failed, and what was read was also delivered
/// and sent.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tally {
    pub queued: i64,
    pub sent: i64,
    pub delivered: i64,
    pub read: i64,
    pub failed: i64,
    /// Meta only charges for messages that were delivered.
    pub paid: i64,
    pub free: i64,
    /// Paid messages in a category without a price, which `cost` leaves out.
    pub unpriced: i64,
    /// In millionths of the currency.
    pub cost: i64,
}

impl Tally {
    pub fn add(&mut self, outcome: &Outcome, prices: &Prices) {
        let count = outcome.messages;
        match outcome.status {
            MessageStatus::Queued => self.queued += count,
            MessageStatus::Failed => self.failed += count,
            MessageStatus::Sent | MessageStatus::Delivered | MessageStatus::Read => self.sent += count,
            MessageStatus::Received => {}
        }
        if outcome.status == MessageStatus::Read {
            self.read += count;
        }
        if !matches!(outcome.status, MessageStatus::Delivered | MessageStatus::Read) {
            return;
        }

        self.delivered += count;
        match outcome.billable {
            Some(true) => {
                self.paid += count;
                let category = outcome.pricing_category.as_deref().unwrap_or_default();
                match prices.find(category, outcome.calling_code.as_deref()) {
                    Some(price) => self.cost += price * count,
                    None => self.unpriced += count,
                }
            }
            Some(false) => self.free += count,
            None => {}
        }
    }

    pub fn total(&self) -> i64 {
        self.queued + self.sent + self.failed
    }

    /// Empty when none of the paid messages has a price.
    pub fn cost_cell(&self) -> Cell {
        if self.paid > 0 && self.unpriced == self.paid {
            Cell::Empty
        } else {
            Cell::Money(self.cost)
        }
    }

    pub fn cost_per_delivered_cell(&self) -> Cell {
        match self.cost_cell() {
            Cell::Money(cost) if self.delivered > 0 => {
                Cell::Money((cost as f64 / self.delivered as f64).round() as i64)
            }
            _ => Cell::Empty,
        }
    }

    pub fn figures(&self, prices: &Prices) -> Vec<Figure> {
        let mut figures = vec![
            Figure::number("Sent", self.sent),
            share("Delivered", self.delivered, self.sent),
            share("Read", self.read, self.sent),
            Figure::number("Failed", self.failed),
        ];
        if !prices.is_empty() {
            figures.push(Figure {
                label: "Estimated cost",
                kind: Kind::Money,
                value: self.cost_cell(),
                note: (self.unpriced > 0).then(|| format!("Without {} messages that have no price", self.unpriced)),
            });
        }

        figures
    }
}

fn share(label: &'static str, part: i64, whole: i64) -> Figure {
    let figure = Figure::number(label, part);

    match super::percent(part, whole) {
        Some(percent) => figure.note(format!("{percent}% of sent")),
        None => figure,
    }
}

/// Adds a column for costs, unless the company has entered no prices.
pub fn cost_columns(prices: &Prices, labels: &[&'static str]) -> Vec<Column> {
    if prices.is_empty() {
        return Vec::new();
    }

    labels.iter().map(|label| Column::new(label, Kind::Money)).collect()
}

pub fn cost_note(prices: &Prices) -> String {
    if prices.is_empty() {
        "Meta doesn’t say what a message cost. Enter your prices to see an estimate.".to_owned()
    } else {
        "Costs are estimates from the prices you entered, also for messages from before you changed them. Meta’s \
         discounts and taxes aren’t in them, so your invoice will differ."
            .to_owned()
    }
}
