//! Civil-date formatting for SigV4 without a date crate.

/// `YYYYMMDDTHHMMSSZ` for a Unix timestamp in seconds (UTC).
pub(crate) fn amz_date_from_unix(secs: u64) -> String {
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (year, month, day) = civil_from_days(days);
    let (h, m, sec) = (rem / 3600, rem % 3600 / 60, rem % 60);
    format!("{year:04}{month:02}{day:02}T{h:02}{m:02}{sec:02}Z")
}

/// Unix seconds of an RFC 3339 timestamp (`Z` or a numeric offset, optional
/// fraction), or `None` when it is not one. Years before 1970 are refused.
pub(crate) fn unix_from_rfc3339(text: &str) -> Option<u64> {
    if text.len() > 64 || !text.is_ascii() {
        return None;
    }
    let bytes = text.as_bytes();
    let num = |from: usize, len: usize| -> Option<u64> {
        let part = text.get(from..from + len)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let separators = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')];
    if bytes.len() < 20 || separators.iter().any(|(at, c)| bytes[*at] != *c) {
        return None;
    }
    let (year, month, day) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    let (hour, minute, second) = (num(11, 2)?, num(14, 2)?, num(17, 2)?);
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let mut rest = 19;
    if bytes[rest] == b'.' {
        let digits = bytes[rest + 1..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits == 0 {
            return None;
        }
        rest += 1 + digits;
    }
    let offset: i64 = match &text[rest..] {
        "Z" | "z" => 0,
        zone if zone.len() == 6 && matches!(zone.as_bytes()[0], b'+' | b'-') => {
            let zone_bytes = zone.as_bytes();
            if zone_bytes[3] != b':' {
                return None;
            }
            let hh = i64::try_from(num(rest + 1, 2)?).ok()?;
            let mm = i64::try_from(num(rest + 4, 2)?).ok()?;
            let signed = hh * 3600 + mm * 60;
            if zone_bytes[0] == b'-' {
                -signed
            } else {
                signed
            }
        }
        _ => return None,
    };
    let days = days_from_civil(year, month, day);
    let local = i64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second).ok()?;
    u64::try_from(local - offset).ok()
}

/// Proleptic Gregorian (year, month, day) to days since 1970-01-01.
fn days_from_civil(year: u64, month: u64, day: u64) -> u64 {
    let y = year - u64::from(month <= 2);
    let era = y / 400;
    let yoe = y % 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::{amz_date_from_unix, unix_from_rfc3339};

    #[test]
    fn parses_rfc3339_instants_the_formatter_prints() {
        let table: &[(&str, Option<u64>)] = &[
            ("1970-01-01T00:00:00Z", Some(0)),
            ("2015-08-30T12:36:00Z", Some(1_440_938_160)),
            ("2024-02-29T00:00:00Z", Some(1_709_164_800)),
            ("2024-02-29T00:00:00.123456Z", Some(1_709_164_800)),
            ("2024-02-29T01:00:00+01:00", Some(1_709_164_800)),
            ("2024-02-28T19:00:00-05:00", Some(1_709_164_800)),
            ("2099-12-31T23:59:59Z", Some(4_102_444_799)),
            ("2024-02-29T00:00:00", None),
            ("2024-13-01T00:00:00Z", None),
            ("1969-12-31T23:59:59Z", None),
            ("not a time", None),
            ("", None),
        ];
        for (text, expected) in table {
            assert_eq!(unix_from_rfc3339(text), *expected, "{text}");
        }
        assert_eq!(unix_from_rfc3339(&"9".repeat(4096)), None);
    }

    #[test]
    fn formats_known_instants() {
        let table: &[(u64, &str)] = &[
            (0, "19700101T000000Z"),
            (86_399, "19700101T235959Z"),
            (951_782_400, "20000229T000000Z"),
            (1_440_938_160, "20150830T123600Z"),
            (1_709_164_799, "20240228T235959Z"),
            (1_709_164_800, "20240229T000000Z"),
            (1_709_251_200, "20240301T000000Z"),
            (4_102_444_799, "20991231T235959Z"),
            (4_102_444_800, "21000101T000000Z"),
            (4_107_542_400, "21000301T000000Z"),
            (1_796_811_300, "20261209T101500Z"),
        ];
        for (secs, expected) in table {
            assert_eq!(amz_date_from_unix(*secs), *expected, "{secs}");
        }
    }
}
