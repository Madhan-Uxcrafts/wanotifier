use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};

/// The most days a report covers.
const MAX_DAYS: i32 = 366;
/// With more days than this, charts show a column for each week.
const MAX_DAILY_COLUMNS: usize = 62;

/// Whole days in a company's timezone, including both ends.
#[derive(Clone, Debug)]
pub struct Period {
    pub from: Date,
    pub to: Date,
    timezone: TimeZone,
}

/// A part of a period in which the clocks don't change.
#[derive(Debug, PartialEq)]
pub struct Stretch {
    pub from: Timestamp,
    /// The first moment after it.
    pub until: Timestamp,
    pub offset: i32,
}

pub struct Columns {
    pub days: Vec<Date>,
    pub weekly: bool,
}

impl Columns {
    pub fn position(&self, day: Date) -> usize {
        self.days.partition_point(|first| *first <= day).saturating_sub(1)
    }
}

impl Period {
    /// Puts the days in order, and leaves out the oldest when there are too many.
    pub fn new(from: Date, to: Date, timezone: &str) -> laravel::Result<Self> {
        let (from, to) = (from.min(to), from.max(to));
        let from = from.max(to.checked_sub((MAX_DAYS - 1).days()).unwrap_or(from));

        Ok(Period {
            from,
            to,
            timezone: TimeZone::get(timezone)?,
        })
    }

    pub fn starts_at(&self) -> laravel::Result<Timestamp> {
        Ok(self.from.to_zoned_datetime(self.timezone.clone())?.timestamp())
    }

    /// The first moment after the last day.
    pub fn ends_at(&self) -> laravel::Result<Timestamp> {
        Ok(self
            .to
            .tomorrow()?
            .to_zoned_datetime(self.timezone.clone())?
            .timestamp())
    }

    pub fn days(&self) -> Vec<Date> {
        self.from.series(1.day()).take_while(|day| *day <= self.to).collect()
    }

    pub fn columns(&self) -> Columns {
        let days = self.days();
        let weekly = days.len() > MAX_DAILY_COLUMNS;

        Columns {
            days: days.into_iter().step_by(if weekly { 7 } else { 1 }).collect(),
            weekly,
        }
    }

    /// Splits the period where the clocks change, so that the database only has to add an offset to find the day.
    pub fn stretches(&self) -> laravel::Result<Vec<Stretch>> {
        let (mut from, end) = (self.starts_at()?, self.ends_at()?);
        let mut stretches = Vec::new();

        while from < end {
            let change = self.timezone.following(from).next().map(|change| change.timestamp());
            let until = change.map_or(end, |change| change.min(end));
            stretches.push(Stretch {
                from,
                until,
                offset: self.timezone.to_offset(from).seconds(),
            });
            from = until;
        }

        Ok(stretches)
    }

    pub fn local(&self, at: Timestamp) -> String {
        at.to_zoned_datetime(self.timezone.clone())
            .strftime("%Y-%m-%d %H:%M")
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use laravel::time::civil::date;

    use super::*;

    #[test]
    fn a_period_splits_where_the_clocks_change() -> laravel::Result<()> {
        let period = Period::new(date(2026, 3, 1), date(2026, 3, 31), "America/New_York")?;
        let change: Timestamp = "2026-03-08T07:00:00Z".parse()?;

        assert_eq!(
            period.stretches()?,
            [
                Stretch {
                    from: "2026-03-01T05:00:00Z".parse()?,
                    until: change,
                    offset: -5 * 3600,
                },
                Stretch {
                    from: change,
                    until: "2026-04-01T04:00:00Z".parse()?,
                    offset: -4 * 3600,
                },
            ]
        );

        Ok(())
    }

    #[test]
    fn a_period_is_in_order_and_at_most_a_year() -> laravel::Result<()> {
        let period = Period::new(date(2026, 5, 9), date(2026, 5, 2), "UTC")?;
        assert_eq!((period.from, period.to), (date(2026, 5, 2), date(2026, 5, 9)));

        let period = Period::new(date(1990, 1, 1), date(2026, 5, 2), "UTC")?;
        assert_eq!(period.days().len(), 366);
        assert_eq!(period.to, date(2026, 5, 2));

        Ok(())
    }

    #[test]
    fn long_periods_have_a_column_for_each_week() -> laravel::Result<()> {
        let columns = Period::new(date(2026, 1, 1), date(2026, 3, 31), "UTC")?.columns();

        assert!(columns.weekly);
        assert_eq!(columns.days[1], date(2026, 1, 8));
        assert_eq!(columns.position(date(2026, 1, 7)), 0);
        assert_eq!(columns.position(date(2026, 1, 8)), 1);

        Ok(())
    }
}
