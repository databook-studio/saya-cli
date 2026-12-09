//! UTC calendar arithmetic without a date crate, for signed requests whose
//! timestamp is part of the signature.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the SigV4 signer slice is the first non-test caller"
    )
)]

/// Year, month (1-12) and day (1-31) of a count of days since 1970-01-01.
pub(crate) fn civil_from_days(days: i64) -> (i64, u32, u32) {
    // Howard Hinnant's days-to-civil: shift to a March-based year so the leap
    // day is the last day of the cycle, then split into 400-year eras.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// `YYYYMMDDTHHMMSSZ` for a Unix time in seconds.
pub(crate) fn basic_utc(unix_secs: u64) -> String {
    let (year, month, day) = civil_from_days((unix_secs / 86_400) as i64);
    let second_of_day = unix_secs % 86_400;
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        second_of_day / 3_600,
        second_of_day % 3_600 / 60,
        second_of_day % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_from_days_matches_known_dates() {
        let table = [
            (0, (1970, 1, 1)),
            (-1, (1969, 12, 31)),
            (59, (1970, 3, 1)),
            (365, (1971, 1, 1)),
            (11_016, (2000, 2, 29)),
            (11_017, (2000, 3, 1)),
            (16_677, (2015, 8, 30)),
            (19_782, (2024, 2, 29)),
            (19_783, (2024, 3, 1)),
            (47_541, (2100, 3, 1)),
            (-719_468, (0, 3, 1)),
        ];
        for (days, expected) in table {
            assert_eq!(civil_from_days(days), expected, "day {days}");
        }
    }

    #[test]
    fn every_day_of_a_leap_cycle_round_trips_in_order() {
        let (mut previous, mut count) = ((1999, 12, 31), 0);
        for days in 10_957..(10_957 + 366 + 365 * 3) {
            let current = civil_from_days(days);
            assert!(current > previous, "{previous:?} then {current:?}");
            assert!((1..=12).contains(&current.1) && (1..=31).contains(&current.2));
            previous = current;
            count += 1;
        }
        assert_eq!(count, 1461);
    }

    #[test]
    fn basic_utc_is_the_compact_iso_form() {
        assert_eq!(basic_utc(0), "19700101T000000Z");
        assert_eq!(basic_utc(1_440_938_160), "20150830T123600Z");
        assert_eq!(basic_utc(1_709_251_199), "20240229T235959Z");
        assert_eq!(basic_utc(4_107_542_400), "21000301T000000Z");
    }
}
