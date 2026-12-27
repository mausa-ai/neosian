//! A reminder that comes back: daily, weekly or monthly from its first date,
//! at the same time of day in the person's time zone. The dates always come
//! from the rule, never from the last one, so putting one off moves that one
//! alone and the 31st stays the 31st after a short month. One that nobody
//! handled moves on by itself, worked out when it is read.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, Unit, Zoned};
use serde::{Deserialize, Serialize};

use super::types::InboxMessage;
use crate::store::time::Stamp;

pub const EVERY: [&str; 3] = ["daily", "weekly", "monthly"];

/// The rule, and where its reminder stands in it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Repeat {
    pub every: String,
    pub timezone: String,
    pub first: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    /// The date of the rule this occurrence stands for; the due time differs
    /// when it was put off.
    pub date: String,
    /// How many dates before this one passed without being completed.
    #[serde(default)]
    pub missed: i64,
}

/// The dates of a rule, counted from its first.
struct Dates<'a> {
    every: &'a str,
    zone: TimeZone,
    first: Zoned,
    until: Option<Date>,
}

fn stamp(text: &str) -> Result<Stamp, String> {
    Stamp::parse(text).map_err(|_| "a repeating reminder has a date that is no stamp".to_string())
}

fn zoned(at: Stamp, zone: &TimeZone) -> Result<Zoned, String> {
    let at = Timestamp::from_microsecond(at.instant()).map_err(|error| error.to_string())?;
    Ok(at.to_zoned(zone.clone()))
}

fn zone(name: &str) -> Result<TimeZone, String> {
    TimeZone::get(name)
        .map_err(|_| format!("unknown timezone '{name}'; use a name such as Europe/Paris"))
}

/// This machine's time zone by its name.
fn here() -> Result<String, String> {
    let zone = TimeZone::try_system().ok();
    zone.and_then(|zone| zone.iana_name().map(str::to_string))
        .ok_or_else(|| {
            "this machine names no timezone; give the user's, such as Europe/Paris".to_string()
        })
}

impl Dates<'_> {
    /// The date `n` steps after the first, or none after the last. A day too
    /// short for the month is its last; an hour the clock skips is the next.
    fn nth(&self, n: i64) -> Option<Stamp> {
        let span = match self.every {
            "daily" => n.days(),
            "weekly" => n.weeks(),
            _ => n.months(),
        };
        let day = self.first.date().checked_add(span).ok()?;
        if self.until.is_some_and(|until| day > until) {
            return None;
        }
        let at = day.to_datetime(self.first.time());
        let at = self.zone.to_ambiguous_zoned(at).compatible().ok()?;
        Some(Stamp::from_micros(at.timestamp().as_microsecond()))
    }

    /// The number of the latest date that is not after `at`; the first when
    /// all are.
    fn number(&self, at: Stamp) -> i64 {
        let Ok(day) = zoned(at, &self.zone).map(|at| at.date()) else {
            return 0;
        };
        let (from, unit, step) = match self.every {
            "daily" => (self.first.date(), Unit::Day, 1),
            "weekly" => (self.first.date(), Unit::Day, 7),
            _ => (self.first.date().first_of_month(), Unit::Month, 1),
        };
        let span = from.until((unit, day)).unwrap_or_default();
        let passed = match unit {
            Unit::Month => i64::from(span.get_months()),
            _ => i64::from(span.get_days()),
        };
        let mut n = passed.div_euclid(step).max(0);
        while n > 0 && self.nth(n).is_none_or(|date| date.instant() > at.instant()) {
            n -= 1;
        }
        n
    }
}

impl Repeat {
    /// A rule whose first date is `due`; without a zone, this machine's.
    pub fn new(
        every: &str,
        due: Stamp,
        until: Option<&str>,
        timezone: Option<&str>,
    ) -> Result<Self, String> {
        let first = due.utc().z();
        let repeat = Self {
            every: every.to_string(),
            timezone: timezone.map_or_else(here, |name| Ok(name.to_string()))?,
            date: first.clone(),
            first,
            until: until.map(str::to_string),
            missed: 0,
        };
        if repeat.dates()?.nth(0).is_none() {
            return Err("until is before the first date".to_string());
        }
        Ok(repeat)
    }

    /// A stored rule, held to what `new` writes. An unknown zone is no reason to
    /// refuse the message: it then stays at its date.
    pub fn validate(&self) -> Result<(), String> {
        stamp(&self.date)?;
        if self.missed < 0 {
            return Err("a repeating reminder has a count that is none".to_string());
        }
        self.rule().map(|_| ())
    }

    fn rule(&self) -> Result<(Stamp, Option<Date>), String> {
        if !EVERY.contains(&self.every.as_str()) {
            return Err("repeat is daily, weekly or monthly".to_string());
        }
        let until = self.until.as_deref().map(|text| {
            text.parse::<Date>()
                .map_err(|_| "until is a date such as 2027-06-30".to_string())
        });
        Ok((stamp(&self.first)?, until.transpose()?))
    }

    fn dates(&self) -> Result<Dates<'_>, String> {
        let (first, until) = self.rule()?;
        let zone = zone(&self.timezone)?;
        Ok(Dates {
            every: &self.every,
            first: zoned(first, &zone)?,
            zone,
            until,
        })
    }

    /// The date after the one this occurrence stands for.
    pub fn next(&self) -> Option<Stamp> {
        let dates = self.dates().ok()?;
        dates.nth(dates.number(stamp(&self.date).ok()?) + 1)
    }

    /// The rule at its first date after `now`, or none when the last has passed:
    /// what completing one leaves.
    pub fn completed(&self, now: Stamp) -> Option<(Self, Stamp)> {
        let dates = self.dates().ok()?;
        let here = dates.number(stamp(&self.date).ok()?);
        let next = dates.nth(here.max(dates.number(now)) + 1)?;
        let repeat = Self {
            date: next.z(),
            missed: 0,
            ..self.clone()
        };
        Some((repeat, next))
    }
}

/// The message as it stands at `now`: a repeating one that nobody completed is
/// at the latest date that has passed, unread, and counts what it skipped. One
/// that a session works on waits until the claim ends.
pub fn current(item: InboxMessage, now: Stamp) -> InboxMessage {
    let Some(repeat) = item.repeat.as_ref().filter(|_| item.status == "open") else {
        return item;
    };
    let (Ok(dates), Ok(date)) = (repeat.dates(), stamp(&repeat.date)) else {
        return item;
    };
    let (from, to) = (dates.number(date), dates.number(now));
    let Some(due) = dates.nth(to).filter(|_| to > from && !item.claimed(now)) else {
        return item;
    };
    let repeat = Repeat {
        date: due.z(),
        missed: repeat.missed + to - from,
        ..repeat.clone()
    };
    let mut next = item.unhandled();
    next.due_at = due;
    next.occurrence += to - from;
    next.repeat = Some(repeat);
    next
}

#[cfg(test)]
mod tests;
