//! How the result of a formula is shown: as the content states it, or as the
//! cells it rests on are. An amount of money times a number is money, and
//! money over money is not.

use std::collections::HashMap;

use super::cell::{Look, Value};
use super::evaluate::{Held, Place};
use super::parse::{Block, Function, Sign, Tree, parse};

const DAY: &str = "yyyy-mm-dd";
const MOMENT: &str = "yyyy-mm-dd hh:mm";
/// The most cells looked at for one workbook, and how deep one leads to another.
const MAX_STEPS: usize = 1_000_000;
const MAX_DEPTH: usize = 120;

/// Functions that give a day, and ones that give a whole number: how many,
/// which one, or a part of a day.
const DAYS: [&str; 6] = [
    "TODAY(",
    "DATE(",
    "EDATE(",
    "EOMONTH(",
    "WORKDAY(",
    "DATEVALUE(",
];
const WHOLE: [&str; 17] = [
    "COUNT",
    "LEN(",
    "ROW",
    "COLUMN",
    "MATCH(",
    "YEAR(",
    "MONTH(",
    "DAY(",
    "DAYS(",
    "WEEK",
    "HOUR(",
    "MINUTE(",
    "SECOND(",
    "RANK",
    "INT(",
    "NETWORKDAYS(",
    "DATEDIF(",
];

/// A formula and the format in `{ }` behind it, such as `=A1/B1 {0.0%}`.
pub(super) fn stated(formula: &str) -> Result<(&str, Option<Look>), String> {
    let inside = formula.trim_end().strip_suffix('}');
    let Some((before, code)) = inside.and_then(|inside| inside.rsplit_once('{')) else {
        return Ok((formula, None));
    };
    // Inside a function the braces hold values.
    if before
        .trim_end()
        .ends_with(['(', ',', '=', '*', '+', '-', '/'])
        || before.is_empty()
    {
        return Ok((formula, None));
    }
    let code = code.trim();
    match known(code) {
        Some(known) => Ok((before.trim_end(), Some(Look::of(&known)))),
        None => Err(format!(
            "the format {{{code}}} is not known: use one like {{0.0%}}, {{#,##0.00}}, {{$0.00}} or \
             {{{DAY}}}"
        )),
    }
}

fn known(code: &str) -> Option<String> {
    if matches!(code, DAY | MOMENT | "hh:mm" | "[h]:mm") {
        return Some(code.to_owned());
    }
    if code == "%" {
        return Some("0.0%".to_owned());
    }
    let money = ["$", "€", "£", "¥"]
        .into_iter()
        .find(|sign| code.starts_with(sign));
    let rest = money.map_or(code, |sign| &code[sign.len()..]);
    let digits = rest
        .strip_suffix('%')
        .filter(|_| money.is_none())
        .unwrap_or(rest);
    let (whole, places) = digits.split_once('.').unwrap_or((digits, "0"));
    let plain = matches!(whole, "0" | "#,##0" | "");
    let zeros = (1..=10).contains(&places.len()) && places.bytes().all(|b| b == b'0');
    if !plain || !zeros || (whole.is_empty() && money.is_none()) {
        return None;
    }
    Some(match money {
        Some(sign) if whole.is_empty() => format!("\"{sign}\"#,##0.00"),
        Some(sign) => format!("\"{sign}\"{rest}"),
        None => rest.to_owned(),
    })
}

/// What a value is an amount of, with the code that shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Money(String),
    Share(String),
    Day(String),
    Number(String),
    /// A number the formula itself holds: it goes with any other.
    Bare,
    /// A text or a truth, which has no format.
    None,
    Unsure,
}

impl Kind {
    fn of(code: &str) -> Self {
        let code = code.to_owned();
        if code.starts_with('"') {
            Self::Money(code)
        } else if code.ends_with('%') {
            Self::Share(code)
        } else if code.contains("yy") {
            Self::Day(code)
        } else {
            Self::Number(code)
        }
    }

    fn is_plain(&self) -> bool {
        matches!(self, Self::Number(_) | Self::Bare)
    }

    /// What both share: the same kind, with the more places of the two.
    fn shared(self, other: Self) -> Self {
        let longer = |a: String, b: String| if b.len() > a.len() { b } else { a };
        let sign = |code: &str| code.chars().nth(1);
        match (self, other) {
            (Self::Money(a), Self::Money(b)) if sign(&a) == sign(&b) => Self::Money(longer(a, b)),
            (Self::Share(a), Self::Share(b)) => Self::Share(longer(a, b)),
            (Self::Day(a), Self::Day(b)) => Self::Day(longer(a, b)),
            (Self::Number(a), Self::Number(b)) => Self::Number(longer(a, b)),
            (Self::Bare | Self::None, kind) | (kind, Self::Bare | Self::None) => kind,
            _ => Self::Unsure,
        }
    }
}

pub(super) struct Shown<'t> {
    tables: &'t [Vec<Vec<Value>>],
    names: &'t [&'t str],
    known: HashMap<Place, Kind>,
    steps: usize,
    depth: usize,
}

impl<'t> Shown<'t> {
    pub(super) fn new(tables: &'t [Vec<Vec<Value>>], names: &'t [&'t str]) -> Self {
        Self {
            tables,
            names,
            known: HashMap::new(),
            steps: 0,
            depth: 0,
        }
    }

    /// How the formula at `place` is shown, when it comes to `result`.
    pub(super) fn look(&mut self, place: Place, result: Option<&Held>) -> Look {
        let (sheet, row, column) = place;
        let value = self
            .tables
            .get(sheet)
            .and_then(|rows| rows.get(row)?.get(column));
        let Some(Value::Formula(formula, stated)) = value else {
            return Look::default();
        };
        if let Some(stated) = stated {
            return stated.clone();
        }
        let whole = match result {
            Some(Held::Number(value)) => Some(value.fract() == 0.0),
            // A text, a truth or an error has no format.
            Some(_) => return Look::default(),
            None => None,
        };
        let code = match self.cell(place) {
            Kind::Money(code) | Kind::Number(code) if whole == Some(false) => two_places(&code),
            Kind::Share(code) => match result {
                Some(Held::Number(value)) if !code.contains('.') && !is_whole(value * 100.0) => {
                    "0.0%".to_owned()
                }
                _ => code,
            },
            Kind::Money(code) | Kind::Day(code) | Kind::Number(code) => code,
            Kind::Bare | Kind::None | Kind::Unsure if whole == Some(true) => String::new(),
            _ if whole.is_none() => by_name(formula).to_owned(),
            _ => "0.00".to_owned(),
        };
        Look::of(&code)
    }

    fn cell(&mut self, place: Place) -> Kind {
        self.steps += 1;
        let (sheet, row, column) = place;
        let tables = self.tables;
        let value = tables
            .get(sheet)
            .and_then(|rows| rows.get(row)?.get(column));
        let (formula, stated) = match value {
            None | Some(Value::Empty | Value::Text { .. }) => return Kind::None,
            Some(Value::Number(_, look, _)) => return Kind::of(look.code()),
            Some(Value::Formula(formula, stated)) => (formula, stated),
        };
        if let Some(look) = stated {
            return Kind::of(look.code());
        }
        if let Some(known) = self.known.get(&place) {
            return known.clone();
        }
        // Met again before it is known, it is in a circle.
        self.known.insert(place, Kind::Unsure);
        let kind = match parse(formula, sheet, self.names) {
            Some(tree) => self.kind(&tree),
            None => Kind::Unsure,
        };
        self.known.insert(place, kind.clone());
        kind
    }

    fn kind(&mut self, tree: &Tree) -> Kind {
        self.depth += 1;
        let kind = if self.depth > MAX_DEPTH || self.steps > MAX_STEPS {
            Kind::Unsure
        } else {
            self.kind_within(tree)
        };
        self.depth -= 1;
        kind
    }

    fn kind_within(&mut self, tree: &Tree) -> Kind {
        match tree {
            Tree::Number(_) | Tree::Percent(_) => Kind::Bare,
            Tree::Text(_) | Tree::Truth(_) => Kind::None,
            Tree::Cells(block) => self.block(*block),
            Tree::Plus(inner) | Tree::Minus(inner) => self.kind(inner),
            Tree::Two(sign, left, right) => {
                let (left, right) = (self.kind(left), self.kind(right));
                two(*sign, left, right)
            }
            Tree::Call(Function::Count | Function::CountA, _) => Kind::Number(String::new()),
            Tree::Call(Function::Round, given) => {
                given.first().map_or(Kind::Unsure, |tree| self.kind(tree))
            }
            // What is asked first has no part in what is shown.
            Tree::Call(function, given) => {
                let skipped = usize::from(*function == Function::If);
                let kinds: Vec<Kind> = given
                    .iter()
                    .skip(skipped)
                    .map(|tree| self.kind(tree))
                    .collect();
                let shared = kinds.into_iter().fold(Kind::None, Kind::shared);
                match (function, shared) {
                    // Days are not added up.
                    (Function::Sum, Kind::Day(_)) => Kind::Unsure,
                    (_, shared) => shared,
                }
            }
        }
    }

    fn block(&mut self, block: Block) -> Kind {
        let tables = self.tables;
        let rows = tables.get(block.sheet).map_or(&[][..], Vec::as_slice);
        let mut shared = Kind::None;
        for (row, cells) in rows
            .iter()
            .enumerate()
            .take(block.to.0 + 1)
            .skip(block.from.0)
        {
            for column in block.from.1..cells.len().min(block.to.1 + 1) {
                shared = shared.shared(self.cell((block.sheet, row, column)));
            }
            if shared == Kind::Unsure || self.steps > MAX_STEPS {
                return Kind::Unsure;
            }
        }
        shared
    }
}

fn two(sign: Sign, left: Kind, right: Kind) -> Kind {
    match sign {
        Sign::Add | Sign::Subtract => match (left, right) {
            (Kind::Day(_), Kind::Day(_)) if sign == Sign::Subtract => Kind::Number(String::new()),
            (Kind::Day(_), Kind::Day(_)) => Kind::Unsure,
            (day @ Kind::Day(_), right) if right.is_plain() => day,
            (left, day @ Kind::Day(_)) if left.is_plain() && sign == Sign::Add => day,
            // One and a share: what something grows by.
            (Kind::Bare, Kind::Share(_)) | (Kind::Share(_), Kind::Bare) => Kind::Bare,
            (left, right) => left.shared(right),
        },
        Sign::Times => match (left, right) {
            (money @ Kind::Money(_), other) | (other, money @ Kind::Money(_))
                if other.is_plain() || matches!(other, Kind::Share(_)) =>
            {
                money
            }
            (left, right) if left.is_plain() && right.is_plain() => left.shared(right),
            _ => Kind::Unsure,
        },
        Sign::Over => match (left, right) {
            (left @ (Kind::Money(_) | Kind::Share(_)), right) if right.is_plain() => left,
            (money @ Kind::Money(_), Kind::Share(_)) => money,
            _ => Kind::Unsure,
        },
        Sign::Power => Kind::Unsure,
        _ => Kind::None,
    }
}

fn is_whole(value: f64) -> bool {
    (value - value.round()).abs() < 1e-9
}

/// A code with room for two places, for a result that is not whole.
fn two_places(code: &str) -> String {
    match code {
        "" => "0.00".to_owned(),
        code if code.contains('.') => code.to_owned(),
        code => format!("{code}.00"),
    }
}

/// For a formula whose result is not known here: what its function gives.
fn by_name(formula: &str) -> &'static str {
    let name = formula.trim_start_matches("_xlfn.").to_uppercase();
    if name.starts_with("NOW(") {
        MOMENT
    } else if DAYS.iter().any(|day| name.starts_with(day)) {
        DAY
    } else if WHOLE.iter().any(|whole| name.starts_with(whole)) {
        ""
    } else {
        "0.00"
    }
}

#[cfg(test)]
#[path = "shown_tests.rs"]
mod tests;
