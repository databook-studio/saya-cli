//! One cell: what its text is taken for, and how it is written.

use chrono::{NaiveDate, NaiveDateTime, Timelike as _};
use unicode_width::UnicodeWidthStr as _;

use super::super::package::escaped;
use super::NAMESPACE;
use super::evaluate::Held;

/// The digits Excel keeps of a number.
const MAX_DIGITS: usize = 15;
/// The widest a column is made, in letters.
pub(super) const MAX_WIDTH: usize = 60;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    Empty,
    Text {
        text: String,
        bold: bool,
    },
    /// A number as it is written, how it is shown, and as it was typed.
    Number(String, Look, String),
    /// A formula, and the format the content states for it.
    Formula(String, Option<Look>),
}

/// How a number is shown: a format code, or nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Look {
    code: String,
    bold: bool,
    wrapped: bool,
}

impl Look {
    pub(super) fn code(&self) -> &str {
        &self.code
    }

    pub(super) fn of(code: &str) -> Self {
        Self {
            code: code.to_owned(),
            ..Self::default()
        }
    }
}

impl Value {
    pub(super) fn text(text: &str, bold: bool) -> Self {
        let text = text.replace("<br>", "\n");
        // The two signs around a whole cell are a mark; others are letters.
        let inner = text
            .strip_prefix("**")
            .and_then(|text| text.strip_suffix("**"));
        match inner.filter(|inner| !inner.is_empty() && !inner.contains("**")) {
            Some(inner) => Self::Text {
                text: inner.to_owned(),
                bold: true,
            },
            None if text.is_empty() => Self::Empty,
            None => Self::Text { text, bold },
        }
    }

    /// What a cell holds. It is a number only where the number shown is the
    /// text that was typed, so that `007` and a card number stay what they are.
    pub(super) fn of(text: &str) -> Self {
        if let Some(rest) = text.strip_prefix('\'').filter(|rest| !rest.is_empty()) {
            // A sign that says: this is text.
            return Self::Text {
                text: rest.replace("<br>", "\n"),
                bold: false,
            };
        }
        amount(text)
            .or_else(|| moment(text))
            .unwrap_or_else(|| Self::text(text, false))
    }

    pub(super) fn width(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Text { text, .. } => text.lines().map(|line| line.width()).max().unwrap_or(0),
            Self::Number(_, _, typed) => typed.width(),
            Self::Formula(..) => 12,
        }
    }

    /// What a formula finds in the cell.
    pub(super) fn held(&self) -> Held {
        match self {
            Self::Empty => Held::Empty,
            Self::Text { text, .. } => Held::Text(text.clone()),
            Self::Number(value, ..) => value.parse().map_or(Held::Empty, Held::Number),
            Self::Formula(formula, _) => Held::Formula(formula.clone()),
        }
    }

    /// The cell as the format writes it, with the result a formula has.
    pub(super) fn xml(
        &self,
        address: &str,
        worked_out: Option<&(Option<Held>, Look)>,
        looks: &mut Looks,
    ) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Text { text, bold } => {
                let style = looks.number(Look {
                    bold: *bold,
                    // Else a long one is cut where the next cell begins.
                    wrapped: text.contains('\n') || text.width() > MAX_WIDTH,
                    ..Look::default()
                });
                format!(
                    "<c r=\"{address}\"{style} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                    kept(text)
                )
            }
            Self::Number(value, look, _) => {
                let style = looks.number(look.clone());
                format!("<c r=\"{address}\"{style}><v>{value}</v></c>")
            }
            Self::Formula(formula, _) => {
                let (result, look) = worked_out.cloned().unwrap_or_default();
                let style = looks.number(look);
                let (kind, value) = result.as_ref().map(stored).unwrap_or_default();
                format!(
                    "<c r=\"{address}\"{style}{kind}><f>{}</f>{value}</c>",
                    escaped(formula)
                )
            }
        }
    }
}

/// The kind of a result, and the result.
fn stored(result: &Held) -> (&'static str, String) {
    let (kind, value) = match result {
        Held::Number(value) if *value != 0.0 && !(1e-6..1e15).contains(&value.abs()) => {
            ("", format!("{value:e}"))
        }
        Held::Number(value) => ("", value.to_string()),
        Held::Text(text) => (" t=\"str\"", kept(text)),
        Held::Truth(truth) => (" t=\"b\"", u8::from(*truth).to_string()),
        Held::Error(name) => (" t=\"e\"", (*name).to_owned()),
        Held::Empty | Held::Formula(_) => return ("", String::new()),
    };
    (kind, format!("<v>{value}</v>"))
}

/// Text that looks like an escaped letter of the format stays what it is.
fn kept(text: &str) -> String {
    let mut out = String::new();
    let mut left = text;
    while let Some(at) = left.find("_x") {
        let code = left.get(at + 2..at + 7);
        let like = code.is_some_and(|code| {
            code.ends_with('_') && code[..4].bytes().all(|b| b.is_ascii_hexdigit())
        });
        out.push_str(&left[..at]);
        out.push_str(if like { "_x005F_x" } else { "_x" });
        left = &left[at + 2..];
    }
    out.push_str(left);
    escaped(&out)
}

/// A number, with a sign of money before it or `%` after it.
fn amount(text: &str) -> Option<Value> {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let money = ["$", "€", "£", "¥"]
        .into_iter()
        .find(|sign| rest.starts_with(sign));
    let rest = money.map_or(rest, |sign| &rest[sign.len()..]);
    let share = rest.strip_suffix('%').filter(|_| money.is_none());
    let digits = share.unwrap_or(rest);
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    if digits.ends_with('.') || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let grouped = whole.contains(',');
    if grouped {
        let mut groups = whole.split(',');
        let first = groups.next()?;
        if !(1..=3).contains(&first.len()) || !groups.all(|group| group.len() == 3) {
            return None;
        }
    }
    let whole = whole.replace(',', "");
    let known = !whole.is_empty() && whole.bytes().all(|b| b.is_ascii_digit());
    let zeros = whole.len() > 1 && whole.starts_with('0');
    if !known || zeros || whole.len() + part.len() > MAX_DIGITS {
        return None;
    }
    let places = if part.is_empty() {
        String::new()
    } else {
        format!(".{}", "0".repeat(part.len()))
    };
    let code = match (money, share, grouped) {
        (Some(sign), _, _) if grouped || whole.len() < 4 => format!("\"{sign}\"#,##0{places}"),
        (Some(sign), _, _) => format!("\"{sign}\"0{places}"),
        (None, Some(_), _) => format!("0{places}%"),
        (None, None, true) => format!("#,##0{places}"),
        // `1.50` is shown as it was typed; `1.5` needs no format for that.
        (None, None, false) if part.ends_with('0') => format!("0{places}"),
        _ => String::new(),
    };
    let value = if share.is_some() {
        hundredth(&whole, part)
    } else {
        join(&whole, part)
    };
    Some(Value::Number(
        format!("{sign}{value}"),
        Look::of(&code),
        text.to_owned(),
    ))
}

fn join(whole: &str, part: &str) -> String {
    if part.is_empty() {
        whole.to_owned()
    } else {
        format!("{whole}.{part}")
    }
}

/// The point two places to the left, digit by digit: no rounding.
fn hundredth(whole: &str, part: &str) -> String {
    let whole = format!("{whole:0>3}");
    let (before, after) = whole.split_at(whole.len() - 2);
    format!("{before}.{after}{part}")
}

/// A day, with a time or without, written with the year first. In any other
/// order it could be another day.
fn moment(text: &str) -> Option<Value> {
    let day = |text: &str| {
        (text.len() == 10).then(|| NaiveDate::parse_from_str(text, "%Y-%m-%d").ok())?
    };
    let (date, seconds, code) = if let Some(date) = day(text) {
        (date, 0, "yyyy-mm-dd")
    } else {
        let code = match text.len() {
            16 => "yyyy-mm-dd hh:mm",
            19 => "yyyy-mm-dd hh:mm:ss",
            _ => return None,
        };
        let long = if text.len() == 16 {
            format!("{text}:00")
        } else {
            text.to_owned()
        };
        let read =
            NaiveDateTime::parse_from_str(&long.replace('T', " "), "%Y-%m-%d %H:%M:%S").ok()?;
        (read.date(), read.time().num_seconds_from_midnight(), code)
    };
    // Before March 1900 the format counts a day that never was.
    let first = NaiveDate::from_ymd_opt(1900, 3, 1)?;
    if date < first {
        return None;
    }
    let days = date
        .signed_duration_since(NaiveDate::from_ymd_opt(1899, 12, 30)?)
        .num_days();
    let value = if seconds == 0 {
        days.to_string()
    } else {
        // Ten places of a day are finer than a second by far.
        let part = f64::from(seconds) / 86_400.0;
        format!("{days}{}", &format!("{part:.10}")[1..])
    };
    Some(Value::Number(value, Look::of(code), text.to_owned()))
}

/// The looks of a workbook, each stated once.
#[derive(Debug, Default)]
pub(super) struct Looks(Vec<Look>);

impl Looks {
    /// The attribute that gives a cell its look; none for the plain one.
    fn number(&mut self, look: Look) -> String {
        if look == Look::default() {
            return String::new();
        }
        let known = self.0.iter().position(|known| *known == look);
        let at = known.unwrap_or_else(|| {
            self.0.push(look);
            self.0.len() - 1
        });
        format!(" s=\"{}\"", at + 1)
    }

    pub(super) fn xml(&self) -> String {
        let (mut codes, mut looks, mut count) = (String::new(), String::new(), 0);
        for (at, look) in self.0.iter().enumerate() {
            let mut code = 0;
            if !look.code.is_empty() {
                code = 164 + at;
                count += 1;
                codes.push_str(&format!(
                    "<numFmt numFmtId=\"{code}\" formatCode=\"{}\"/>",
                    escaped(&look.code)
                ));
            }
            let font = usize::from(look.bold);
            let wrapped = if look.wrapped {
                " applyAlignment=\"1\"><alignment wrapText=\"1\" vertical=\"top\"/></xf>"
            } else {
                "/>"
            };
            looks.push_str(&format!(
                "<xf numFmtId=\"{code}\" fontId=\"{font}\" fillId=\"0\" borderId=\"0\" xfId=\"0\" \
                 applyNumberFormat=\"1\" applyFont=\"1\"{wrapped}"
            ));
        }
        let codes = if count == 0 {
            codes
        } else {
            format!("<numFmts count=\"{count}\">{codes}</numFmts>")
        };
        let font = "<sz val=\"10\"/><name val=\"Arial\"/><family val=\"2\"/>";
        format!(
            "<styleSheet xmlns=\"{NAMESPACE}\">{codes}<fonts count=\"2\"><font>{font}</font><font><b/>{font}\
             </font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill>\
             <patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/>\
             <right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\">\
             <xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
             <cellXfs count=\"{}\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>\
             {looks}</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/>\
             </cellStyles></styleSheet>",
            self.0.len() + 1
        )
    }
}

#[cfg(test)]
#[path = "cell_tests.rs"]
mod tests;
