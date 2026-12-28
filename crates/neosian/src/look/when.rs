//! A time as a person says it, in this computer's time zone: `today 09:00`,
//! `Sat 2 Jan`, `2 Jan 2028`.

use crate::store::time::Stamp;
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};

pub struct Clock {
    now: Zoned,
}

impl Clock {
    pub fn here() -> Self {
        Self::at(Stamp::now(), TimeZone::system())
    }

    pub fn at(now: Stamp, zone: TimeZone) -> Self {
        Self {
            now: zoned(now, zone),
        }
    }

    pub fn passed(&self, at: Stamp) -> bool {
        zoned(at, self.now.time_zone().clone()) <= self.now
    }

    /// The day, with the hour where it is near enough to matter.
    pub fn say(&self, at: Stamp) -> String {
        let at = zoned(at, self.now.time_zone().clone());
        let days = (at.date() - self.now.date()).get_days();
        match days {
            0 => at.strftime("today %H:%M").to_string(),
            1 => at.strftime("tomorrow %H:%M").to_string(),
            -1 => at.strftime("yesterday %H:%M").to_string(),
            -180..=180 => at.strftime("%a %-d %b").to_string(),
            _ => at.strftime("%-d %b %Y").to_string(),
        }
    }

    /// The day and the hour, whenever it is.
    pub fn exact(&self, at: Stamp) -> String {
        let said = self.say(at);
        if said.contains(':') {
            return said;
        }
        let at = zoned(at, self.now.time_zone().clone());
        format!("{said}, {}", at.strftime("%H:%M"))
    }
}

/// A stored time outside what a calendar holds is shown as the nearest one.
fn zoned(at: Stamp, zone: TimeZone) -> Zoned {
    let micros = at.instant();
    let edge = if micros < 0 {
        Timestamp::MIN
    } else {
        Timestamp::MAX
    };
    Timestamp::from_microsecond(micros)
        .unwrap_or(edge)
        .to_zoned(zone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_said_as_near_as_it_is() {
        let paris = TimeZone::get("Europe/Paris").unwrap();
        let clock = Clock::at(Stamp::parse("2026-12-28T10:00:00Z").unwrap(), paris);
        let said = |at: &str| clock.say(Stamp::parse(at).unwrap());
        assert_eq!(said("2026-12-28T08:00:00Z"), "today 09:00");
        assert_eq!(said("2026-12-28T23:30:00Z"), "tomorrow 00:30");
        assert_eq!(said("2026-12-26T23:30:00Z"), "yesterday 00:30");
        assert_eq!(said("2027-01-02T09:00:00Z"), "Sat 2 Jan");
        assert_eq!(said("2028-01-02T09:00:00Z"), "2 Jan 2028");
        assert_eq!(said("2025-01-02T09:00:00Z"), "2 Jan 2025");
        let exact = |at: &str| clock.exact(Stamp::parse(at).unwrap());
        assert_eq!(exact("2027-01-02T09:00:00Z"), "Sat 2 Jan, 10:00");
        assert_eq!(exact("2026-12-28T08:00:00Z"), "today 09:00");
        assert!(clock.passed(Stamp::parse("2026-12-28T10:00:00Z").unwrap()));
        assert!(!clock.passed(Stamp::parse("2026-12-28T10:00:01Z").unwrap()));
    }
}
