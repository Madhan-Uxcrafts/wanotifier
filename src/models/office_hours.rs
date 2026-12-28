use laravel::db;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, Time};
use laravel::validation::InvalidInput;
use serde::Serialize;

use crate::models::{Automation, AutomationKind, Company};

const MAX_HOURS_A_DAY: usize = 6;
const MAX_DAYS_OFF: usize = 100;

/// How far back to look for the last time a company was open, which is longer than all its days off together.
const DAYS_BACK: usize = 200;

/// When a company is open, in its own timezone.
#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize, db::Json)]
pub struct OfficeHours {
    /// Monday to Sunday.
    #[validate(min_items(7), max_items(7))]
    pub days: Vec<Vec<OpenHours>>,
    #[serde(default)]
    pub days_off: Vec<DayOff>,
}

#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OpenHours {
    pub opens_at: Time,
    /// Midnight means the end of the day.
    pub closes_at: Time,
}

#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DayOff {
    pub date: Date,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OfficeState {
    Open {
        since: Timestamp,
    },
    /// `since` is `None` when it hasn't been open for a very long time.
    Closed {
        since: Option<Timestamp>,
    },
}

impl OfficeHours {
    pub async fn of(company: &Company) -> laravel::Result<OfficeHours> {
        let automation = Automation::of(company.id, AutomationKind::OutOfOffice).await?;

        Ok(automation.office_hours.unwrap_or_default())
    }

    pub fn state_at(&self, moment: Timestamp, timezone: &str) -> laravel::Result<OfficeState> {
        let mut open_since: Option<Timestamp> = None;
        let mut date = moment.in_tz(timezone)?.date();

        for _ in 0..DAYS_BACK {
            for hours in self.on(date).iter().rev() {
                let opened = moment_of(date, hours.opens_at, timezone)?;
                let closing_date = if hours.closes_at == Time::midnight() {
                    date.tomorrow()?
                } else {
                    date
                };
                let closed = moment_of(closing_date, hours.closes_at, timezone)?;

                match open_since {
                    _ if opened > moment => {}
                    None if closed <= moment => return Ok(OfficeState::Closed { since: Some(closed) }),
                    // Hours that go on past midnight are written down as two ranges that touch...
                    Some(since) if closed < since => return Ok(OfficeState::Open { since }),
                    _ => open_since = Some(opened),
                }
            }
            date = date.yesterday()?;
        }

        Ok(match open_since {
            Some(since) => OfficeState::Open { since },
            None => OfficeState::Closed { since: None },
        })
    }

    fn on(&self, date: Date) -> &[OpenHours] {
        if self.days_off.iter().any(|day_off| day_off.date == date) {
            return &[];
        }

        usize::try_from(date.weekday().to_monday_zero_offset())
            .ok()
            .and_then(|day| self.days.get(day))
            .map_or(&[], Vec::as_slice)
    }

    /// Puts everything in order, and tidies the names.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        for hours in &mut self.days {
            hours.sort_by_key(|hours| hours.opens_at);
        }
        for day_off in &mut self.days_off {
            day_off.name = day_off
                .name
                .take()
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty());
        }
        self.days_off.sort_by_key(|day_off| day_off.date);
        self.days_off.dedup_by_key(|day_off| day_off.date);

        self
    }

    /// Checks normalized hours. Errors are named after the day, such as `office_hours.days.0`.
    pub fn validate(&self) -> laravel::Result<()> {
        let mut errors = InvalidInput::new();

        if self.days.iter().all(Vec::is_empty) {
            errors.add("office_hours", "Add hours to at least one weekday.");
        }
        for (day, hours) in self.days.iter().enumerate() {
            let field = format!("office_hours.days.{day}");
            if hours.len() > MAX_HOURS_A_DAY {
                errors.add(
                    field.clone(),
                    format!("Use at most {MAX_HOURS_A_DAY} time ranges a day."),
                );
            }
            if hours.iter().any(|hours| hours.end() <= hours.opens_at) {
                errors.add(field, "Closing time must be after opening time.");
            } else if hours.windows(2).any(|pair| pair[1].opens_at < pair[0].end()) {
                errors.add(field, "These times overlap.");
            }
        }
        if self.days_off.len() > MAX_DAYS_OFF {
            errors.add("office_hours.days_off", format!("Use at most {MAX_DAYS_OFF} days off."));
        }
        for (index, day_off) in self.days_off.iter().enumerate() {
            if day_off.name.as_ref().is_some_and(|name| name.chars().count() > 100) {
                errors.add(
                    format!("office_hours.days_off.{index}"),
                    "Use at most 100 characters for the name.",
                );
            }
        }

        if errors.is_empty() { Ok(()) } else { Err(errors.into()) }
    }
}

fn moment_of(date: Date, time: Time, timezone: &str) -> laravel::Result<Timestamp> {
    Ok(date.to_datetime(time).in_tz(timezone)?.timestamp())
}

impl OpenHours {
    fn end(&self) -> Time {
        if self.closes_at == Time::midnight() {
            Time::MAX
        } else {
            self.closes_at
        }
    }
}

/// Nine to six, Monday to Friday.
impl Default for OfficeHours {
    fn default() -> Self {
        let hours = OpenHours {
            opens_at: Time::constant(9, 0, 0, 0),
            closes_at: Time::constant(18, 0, 0, 0),
        };

        OfficeHours {
            days: (0..7)
                .map(|day| if day < 5 { vec![hours.clone()] } else { Vec::new() })
                .collect(),
            days_off: Vec::new(),
        }
    }
}
