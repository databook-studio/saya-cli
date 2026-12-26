//! A number in the fifteen digits Excel keeps, and rounded as it rounds.

/// A number as its digits and where its point is: `0.d1d2d3.. * 10^point`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Decimal {
    pub negative: bool,
    digits: Vec<u8>,
    point: i32,
}

/// The most digits a number is said to have.
const DIGITS: usize = 15;
/// Numbers with more places before or after the point are written with a power.
const PLAIN: std::ops::RangeInclusive<i32> = -8..=21;

impl Decimal {
    pub(crate) fn of(value: f64) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }
        let written = format!("{:.*e}", DIGITS - 1, value.abs());
        let (digits, power) = written.split_once('e')?;
        let digits: Vec<u8> = digits
            .bytes()
            .filter(u8::is_ascii_digit)
            .map(|digit| digit - b'0')
            .collect();
        let mut decimal = Self {
            negative: value < 0.0,
            digits,
            point: power.parse::<i32>().ok()? + 1,
        };
        decimal.trim();
        Some(decimal)
    }

    fn trim(&mut self) {
        while self.digits.last() == Some(&0) {
            self.digits.pop();
        }
        if self.digits.is_empty() {
            self.negative = false;
            self.point = 1;
        }
    }

    /// Moves the point: a percentage is a hundred times what is saved.
    pub(crate) fn times_ten(&mut self, power: i32) {
        if !self.digits.is_empty() {
            self.point += power;
        }
    }

    /// Rounds to `places` after the point, half away from nothing. True when
    /// digits were given up.
    pub(crate) fn round(&mut self, places: usize) -> bool {
        let keep = self.point + i32::try_from(places).unwrap_or(i32::MAX / 2);
        let Ok(keep) = usize::try_from(keep) else {
            let some = !self.digits.is_empty();
            self.digits.clear();
            self.trim();
            return some;
        };
        if keep >= self.digits.len() {
            return false;
        }
        let up = self.digits[keep] >= 5;
        self.digits.truncate(keep);
        if up {
            let mut at = keep;
            loop {
                if at == 0 {
                    self.digits.insert(0, 1);
                    self.point += 1;
                    break;
                }
                at -= 1;
                if self.digits[at] < 9 {
                    self.digits[at] += 1;
                    break;
                }
                self.digits[at] = 0;
            }
        }
        self.trim();
        true
    }

    /// Its digits before and after the point, without a sign.
    pub(crate) fn halves(&self) -> (String, String) {
        let digit = |at: i32| {
            let digit = usize::try_from(at).ok().and_then(|at| self.digits.get(at));
            char::from(b'0' + digit.copied().unwrap_or(0))
        };
        let whole: String = (0..self.point).map(digit).collect();
        let last = i32::try_from(self.digits.len()).unwrap_or(0);
        let rest = (self.point.min(0)..last)
            .filter(|at| *at >= self.point)
            .map(digit)
            .collect();
        (if whole.is_empty() { "0".into() } else { whole }, rest)
    }

    /// As it is saved.
    pub(crate) fn plain(&self) -> String {
        let sign = if self.negative { "-" } else { "" };
        if PLAIN.contains(&self.point) {
            let (whole, rest) = self.halves();
            let dot = if rest.is_empty() { "" } else { "." };
            return format!("{sign}{whole}{dot}{rest}");
        }
        let mut scaled = self.clone();
        scaled.point = 1;
        scaled.negative = false;
        format!("{sign}{}E{:+}", scaled.plain(), self.point - 1)
    }

    pub(crate) fn power(&self) -> i32 {
        self.point - 1
    }

    pub(crate) fn is_nothing(&self) -> bool {
        self.digits.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(value: f64) -> String {
        Decimal::of(value).unwrap().plain()
    }

    #[test]
    fn a_number_is_written_as_it_was_typed() {
        assert_eq!(plain(0.1 + 0.2), "0.3");
        assert_eq!(plain(-1234.5), "-1234.5");
        assert_eq!(plain(0.0), "0");
        assert_eq!(plain(100.0), "100");
        assert_eq!(plain(0.00012), "0.00012");
        assert_eq!(plain(1e300), "1E+300");
        assert_eq!(plain(1.5e-12), "1.5E-12");
        assert_eq!(plain(123_456_789_012_345.0), "123456789012345");
    }

    #[test]
    fn rounding_carries_and_says_that_it_dropped_something() {
        for (value, places, text, dropped) in [
            (2.675, 2, "2.68", true),
            (9.999, 2, "10", true),
            (0.004, 2, "0", true),
            (0.5, 0, "1", true),
            (1.25, 2, "1.25", false),
            (12.0, 0, "12", false),
        ] {
            let mut decimal = Decimal::of(value).unwrap();
            assert_eq!(decimal.round(places), dropped, "{value}");
            assert_eq!(decimal.plain(), text, "{value}");
        }
    }
}
