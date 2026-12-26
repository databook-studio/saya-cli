//! A saved number as its format shows it. Where the shown form gives up
//! digits, the saved one stands beside it.

use chrono::{Days, NaiveDate};

use super::code::{Amount, Format, When};
use crate::documents::decimal::Decimal;

/// The last day the format can name.
const LAST_DAY: f64 = 2_958_466.0;
const DAY_SECONDS: f64 = 86_400.0;

pub(super) fn shown(saved: &str, format: &Format, from_1904: bool) -> String {
    let Some(value) = saved.trim().parse::<f64>().ok() else {
        return saved.to_owned();
    };
    let Some(decimal) = Decimal::of(value) else {
        return saved.to_owned();
    };
    let plain = decimal.plain();
    match format {
        Format::General => plain,
        Format::When(when) => moment(value, *when, from_1904).unwrap_or(plain),
        Format::Amount(amounts) => as_amount(decimal, amounts, plain),
    }
}

fn as_amount(mut decimal: Decimal, amounts: &[Amount], plain: String) -> String {
    let own_sign = amounts.len() > 1 && decimal.negative;
    let which = match amounts {
        [_, _, zero] if decimal.is_nothing() => zero,
        [_, below, ..] if decimal.negative => below,
        [first, ..] => first,
        [] => return plain,
    };
    if which.silent {
        // Words in the place of the number, or nothing at all.
        let words = format!("{}{}", which.before, which.after);
        return if words.trim().is_empty() {
            format!("{plain} (not shown by its format)")
        } else {
            format!("{} (saved {plain})", words.trim())
        };
    }
    let sign = if decimal.negative && !own_sign {
        "-"
    } else {
        ""
    };
    decimal.times_ten(which.moved);
    let power = decimal.power();
    if which.power {
        decimal.times_ten(-power);
    }
    let dropped = decimal.round(which.most);
    let (mut whole, mut rest) = decimal.halves();
    while rest.len() < which.least {
        rest.push('0');
    }
    while whole.len() < which.whole {
        whole.insert(0, '0');
    }
    if which.grouped {
        whole = grouped(&whole);
    }
    let dot = if rest.is_empty() { "" } else { "." };
    let raised = if which.power {
        format!("E{power:+03}")
    } else {
        String::new()
    };
    let before = &which.before;
    let shown = format!("{sign}{before}{whole}{dot}{rest}{raised}{}", which.after);
    let shown = shown.trim().to_owned();
    if dropped || which.moved < 0 {
        format!("{shown} (saved {plain})")
    } else {
        shown
    }
}

fn grouped(whole: &str) -> String {
    let mut text = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// A moment, always in one order: `03/04` is another day in another country.
fn moment(value: f64, when: When, from_1904: bool) -> Option<String> {
    if !(0.0..LAST_DAY).contains(&value) {
        return None;
    }
    let mut day = value.floor();
    let mut seconds = ((value - day) * DAY_SECONDS).round();
    if seconds >= DAY_SECONDS {
        day += 1.0;
        seconds = 0.0;
    }
    // Both are whole, and smaller than the bounds above.
    let (day, seconds) = (day as u64, seconds as u64);
    let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let clock = |hours: u64| {
        if rest == 0 {
            format!("{hours:02}:{minutes:02}")
        } else {
            format!("{hours:02}:{minutes:02}:{rest:02}")
        }
    };
    if when.elapsed {
        return Some(clock(day * 24 + hours));
    }
    let date = date(day, from_1904)?;
    Some(match (when.day || day > 0, when.time || seconds > 0) {
        (true, true) => format!("{date} {}", clock(hours)),
        (true, false) => date,
        (false, _) => clock(hours),
    })
}

fn date(day: u64, from_1904: bool) -> Option<String> {
    let start = |year, month, day| NaiveDate::from_ymd_opt(year, month, day);
    let first = match day {
        _ if from_1904 => start(1904, 1, 1),
        // The format holds a day that never was.
        60 => return Some("1900-02-29".to_owned()),
        0..=59 => start(1899, 12, 31),
        _ => start(1899, 12, 30),
    };
    Some(first?.checked_add_days(Days::new(day))?.to_string())
}

#[cfg(test)]
#[path = "number_tests.rs"]
mod tests;
