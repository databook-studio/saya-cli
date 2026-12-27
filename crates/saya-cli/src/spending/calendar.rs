//! The day a call counts into: the one the computer's own calendar shows.

use chrono::{Datelike, NaiveDateTime};
use saya_store::SpendingDay;

/// Read once per call and stored with it, so no later change of clock, time
/// zone or daylight saving moves what was already counted, and a day is never
/// computed as a number of hours.
pub(super) fn today() -> SpendingDay {
    day_of(chrono::Local::now().naive_local())
}

fn day_of(shown: NaiveDateTime) -> SpendingDay {
    SpendingDay::new(shown.year(), shown.month(), shown.day())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, FixedOffset, Utc};

    fn shown(utc: &str, offset_hours: i32) -> SpendingDay {
        let at: DateTime<Utc> = utc.parse().unwrap();
        let zone = FixedOffset::east_opt(offset_hours * 3600).unwrap();
        day_of(at.with_timezone(&zone).naive_local())
    }

    #[test]
    fn the_day_and_the_month_are_the_ones_the_wall_clock_shows() {
        assert_eq!(shown("2026-12-31T23:30:00Z", 0).as_str(), "2026-12-31");
        let sydney = shown("2026-12-31T23:30:00Z", 11);
        assert_eq!(sydney.as_str(), "2027-01-01");
        assert_eq!(sydney.month(), "2027-01");
        assert_eq!(shown("2027-01-01T02:00:00Z", -5).month(), "2026-12");
    }

    /// A day of 25 hours stays one day, and one of 23 hours too: the offset
    /// changes at the switch, the date only at midnight.
    #[test]
    fn a_change_to_or_from_summer_time_starts_no_new_day() {
        assert_eq!(shown("2026-10-24T22:00:00Z", 2).as_str(), "2026-10-25");
        assert_eq!(shown("2026-10-25T22:59:00Z", 1).as_str(), "2026-10-25");
        assert_eq!(shown("2026-10-25T23:00:00Z", 1).as_str(), "2026-10-26");
        assert_eq!(shown("2026-03-28T23:00:00Z", 1).as_str(), "2026-03-29");
        assert_eq!(shown("2026-03-29T21:59:00Z", 2).as_str(), "2026-03-29");
        assert_eq!(shown("2026-03-29T22:00:00Z", 2).as_str(), "2026-03-30");
    }
}
