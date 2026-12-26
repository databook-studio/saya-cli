//! The results of formulas, for programs that show a file and work nothing
//! out. A result is given only where it is sure to be the one a spreadsheet
//! program comes to: whatever is in doubt has none, and nothing that rests on
//! it has one either.

use std::collections::HashMap;

use super::parse::{Block, Function, Sign, Tree, parse};
use crate::documents::decimal::Decimal;

/// The most values looked at for one workbook.
const MAX_STEPS: usize = 2_000_000;
/// How deep one formula may lead to another, their own trees counted.
const MAX_DEPTH: usize = 160;

/// What a cell holds.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Held {
    Empty,
    Number(f64),
    Text(String),
    Truth(bool),
    /// An error, by its name.
    Error(&'static str),
    Formula(String),
}

const DIVISION: Held = Held::Error("#DIV/0!");
const NUMBER: Held = Held::Error("#NUM!");

/// The cells of each sheet, row by row.
pub(super) type Sheets = Vec<Vec<Vec<Held>>>;

/// A cell: its sheet, its row and its column, from 0.
pub(super) type Place = (usize, usize, usize);

/// The result of each formula that has a sure one, by sheet, row and column.
pub(super) fn results(sheets: &Sheets, names: &[&str]) -> HashMap<Place, Held> {
    let mut working = Working {
        sheets,
        names,
        known: HashMap::new(),
        steps: 0,
        depth: 0,
    };
    for (sheet, rows) in sheets.iter().enumerate() {
        for (row, cells) in rows.iter().enumerate() {
            for (column, held) in cells.iter().enumerate() {
                if matches!(held, Held::Formula(_)) {
                    working.cell((sheet, row, column));
                }
            }
        }
    }
    let known = working.known.into_iter();
    known
        .filter_map(|(place, found)| match found {
            Found::Sure(held) => Some((place, held)),
            Found::Open | Found::Unsure => None,
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
enum Found {
    /// It is being worked out: to meet it again is a circle.
    Open,
    Unsure,
    Sure(Held),
}

struct Working<'s> {
    sheets: &'s Sheets,
    names: &'s [&'s str],
    known: HashMap<Place, Found>,
    steps: usize,
    depth: usize,
}

impl Working<'_> {
    /// Counts one step. `None` when there were too many.
    fn step(&mut self) -> Option<()> {
        self.steps += 1;
        (self.steps <= MAX_STEPS).then_some(())
    }

    fn cell(&mut self, place: Place) -> Option<Held> {
        self.step()?;
        let (sheet, row, column) = place;
        let sheets = self.sheets;
        let held = sheets.get(sheet)?.get(row).and_then(|row| row.get(column));
        let formula = match held {
            None => return Some(Held::Empty),
            Some(Held::Formula(formula)) => formula,
            Some(held) => return Some(held.clone()),
        };
        match self.known.get(&place) {
            Some(Found::Sure(held)) => return Some(held.clone()),
            // A circle: none of its cells has a result.
            Some(Found::Open | Found::Unsure) => return None,
            None => {}
        }
        self.known.insert(place, Found::Open);
        let tree = parse(formula, sheet, self.names);
        let result = tree
            .and_then(|tree| self.value(&tree))
            .map(|held| match held {
                // A formula that comes to an empty cell shows nothing as 0.
                Held::Empty => Held::Number(0.0),
                held => held,
            });
        let found = result.clone().map_or(Found::Unsure, Found::Sure);
        self.known.insert(place, found);
        result
    }

    fn value(&mut self, tree: &Tree) -> Option<Held> {
        self.step()?;
        self.depth += 1;
        let value = if self.depth > MAX_DEPTH {
            None
        } else {
            self.value_within(tree)
        };
        self.depth -= 1;
        value
    }

    fn value_within(&mut self, tree: &Tree) -> Option<Held> {
        match tree {
            Tree::Number(value) => Some(Held::Number(*value)),
            Tree::Text(text) => Some(Held::Text(text.clone())),
            Tree::Truth(truth) => Some(Held::Truth(*truth)),
            Tree::Cells(block) if block.is_one() => {
                self.cell((block.sheet, block.from.0, block.from.1))
            }
            // More cells where one value stands: which one is meant is the
            // program's to say.
            Tree::Cells(_) => None,
            Tree::Plus(inner) => self.value(inner),
            Tree::Minus(inner) => {
                let value = self.value(inner)?;
                amount(value)?.map_or_else(Some, |value| Some(Held::Number(0.0 - value)))
            }
            Tree::Percent(inner) => {
                let value = self.value(inner)?;
                amount(value)?.map_or_else(Some, |value| Some(Held::Number(value / 100.0)))
            }
            Tree::Two(sign, left, right) => {
                let left = self.value(left)?;
                let right = self.value(right)?;
                two(*sign, left, right)
            }
            Tree::Call(Function::If, given) => self.choice(given),
            Tree::Call(Function::Round, given) => {
                let value = self.value(given.first()?)?;
                let places = self.value(given.get(1)?)?;
                match (amount(value)?, amount(places)?) {
                    (Err(error), _) | (_, Err(error)) => Some(error),
                    (Ok(value), Ok(places)) => rounded(value, places),
                }
            }
            Tree::Call(function, given) => self.gathered(*function, given),
        }
    }

    /// Both ways are worked out: a doubt in the one not taken is a doubt too,
    /// as it could be a circle.
    fn choice(&mut self, given: &[Tree]) -> Option<Held> {
        let asked = self.value(given.first()?)?;
        let yes = self.value(given.get(1)?)?;
        let no = match given.get(2) {
            Some(tree) => self.value(tree)?,
            None => Held::Truth(false),
        };
        match amount(asked)? {
            Err(error) => Some(error),
            Ok(asked) => Some(if asked == 0.0 { no } else { yes }),
        }
    }

    /// The functions over many values. In cells only numbers count for them,
    /// and an error is their result.
    fn gathered(&mut self, function: Function, given: &[Tree]) -> Option<Held> {
        let (mut numbers, mut filled) = (Vec::new(), 0usize);
        let mut error = None;
        let counts = matches!(function, Function::Count | Function::CountA);
        for tree in given {
            let (held, in_cells) = match tree {
                Tree::Cells(block) => (self.cells(*block)?, true),
                tree => (vec![self.value(tree)?], false),
            };
            for held in held {
                filled += usize::from(held != Held::Empty);
                match held {
                    Held::Number(value) => numbers.push(value),
                    Held::Truth(truth) if !in_cells => numbers.push(f64::from(u8::from(truth))),
                    // Text given by itself may be taken for a number.
                    Held::Text(_) if !in_cells && function != Function::CountA => return None,
                    Held::Error(name) if !counts => {
                        error.get_or_insert(name);
                    }
                    _ => {}
                }
            }
        }
        if let Some(name) = error {
            return Some(Held::Error(name));
        }
        // No text can hold so many cells that a count is not exact.
        let count = |count: usize| Held::Number(count as f64);
        let result = match function {
            Function::Count => return Some(count(numbers.len())),
            Function::CountA => return Some(count(filled)),
            Function::Sum => sum(&numbers)?,
            Function::Average if numbers.is_empty() => return Some(DIVISION),
            Function::Average => sum(&numbers)? / numbers.len() as f64,
            Function::Min => numbers.iter().copied().reduce(f64::min).unwrap_or(0.0),
            Function::Max => numbers.iter().copied().reduce(f64::max).unwrap_or(0.0),
            Function::Round | Function::If => return None,
        };
        finite(result)
    }

    /// The cells of a block that the sheet has: the others are empty.
    fn cells(&mut self, block: Block) -> Option<Vec<Held>> {
        let sheets = self.sheets;
        let rows = sheets.get(block.sheet)?;
        let mut held = Vec::new();
        for row in block.from.0..=block.to.0.min(rows.len().saturating_sub(1)) {
            let wide = rows.get(row).map_or(0, Vec::len);
            for column in block.from.1..(block.to.1 + 1).min(wide) {
                held.push(self.cell((block.sheet, row, column))?);
            }
            self.step()?;
        }
        Some(held)
    }
}

/// The number a value counts as, or the error it is. `None` for text, which a
/// program may take for a number or a day by the rules of its country.
fn amount(value: Held) -> Option<Result<f64, Held>> {
    match value {
        Held::Number(value) => Some(Ok(value)),
        Held::Truth(truth) => Some(Ok(f64::from(u8::from(truth)))),
        Held::Empty => Some(Ok(0.0)),
        error @ Held::Error(_) => Some(Err(error)),
        Held::Text(_) | Held::Formula(_) => None,
    }
}

fn two(sign: Sign, left: Held, right: Held) -> Option<Held> {
    if let error @ Held::Error(_) = left {
        return Some(error);
    }
    if let error @ Held::Error(_) = right {
        return Some(error);
    }
    let order = matches!(
        sign,
        Sign::Equal
            | Sign::Unequal
            | Sign::Less
            | Sign::More
            | Sign::LessOrEqual
            | Sign::MoreOrEqual
    );
    if order {
        return compared(sign, &left, &right).map(Held::Truth);
    }
    let (Ok(left), Ok(right)) = (amount(left)?, amount(right)?) else {
        return None;
    };
    match sign {
        Sign::Add => finite(sum(&[left, right])?),
        Sign::Subtract => finite(sum(&[left, -right])?),
        Sign::Times => finite(left * right),
        Sign::Over if right == 0.0 => Some(DIVISION),
        Sign::Over => finite(left / right),
        Sign::Power if left == 0.0 && right == 0.0 => Some(NUMBER),
        Sign::Power if left == 0.0 && right < 0.0 => Some(DIVISION),
        // A root of a negative number can have a result here that a power has
        // not.
        Sign::Power if left < 0.0 && right.fract() != 0.0 => None,
        Sign::Power => finite(left.powf(right)),
        _ => None,
    }
}

fn finite(value: f64) -> Option<Held> {
    if !value.is_finite() {
        return Some(NUMBER);
    }
    // There is one nothing in a workbook, without a sign.
    Some(Held::Number(value + 0.0))
}

/// A sum. What is left of numbers that all but cancel each other is made up of
/// their last digits, where programs differ: then there is none.
fn sum(numbers: &[f64]) -> Option<f64> {
    let total: f64 = numbers.iter().sum();
    let largest = numbers
        .iter()
        .fold(0.0f64, |most, value| most.max(value.abs()));
    (total == 0.0 || total.abs() > largest * 1e-13).then_some(total)
}

fn compared(sign: Sign, left: &Held, right: &Held) -> Option<bool> {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let blank = |other: &Held| match other {
        Held::Text(_) => Held::Text(String::new()),
        Held::Truth(_) => Held::Truth(false),
        _ => Held::Number(0.0),
    };
    let (left, right) = match (left, right) {
        (Held::Empty, other) => (blank(other), other.clone()),
        (other, Held::Empty) => (other.clone(), blank(other)),
        (left, right) => (left.clone(), right.clone()),
    };
    let order = match (&left, &right) {
        (Held::Number(left), Held::Number(right)) => {
            let near = (left - right).abs() <= left.abs().max(right.abs()) * 1e-13;
            if near && left != right {
                return None;
            }
            left.partial_cmp(right)?
        }
        (Held::Truth(left), Held::Truth(right)) => left.cmp(right),
        (Held::Text(left), Held::Text(right)) => {
            let same = left == right || left.is_ascii() && left.eq_ignore_ascii_case(right);
            let plain = same || left.is_ascii() && right.is_ascii();
            // Which text comes first is a matter of language.
            return match sign {
                Sign::Equal if plain => Some(same),
                Sign::Unequal if plain => Some(!same),
                _ => None,
            };
        }
        // A number, a text and a truth are never the same.
        _ => {
            return match sign {
                Sign::Equal => Some(false),
                Sign::Unequal => Some(true),
                _ => None,
            };
        }
    };
    Some(match sign {
        Sign::Equal => order == Equal,
        Sign::Unequal => order != Equal,
        Sign::Less => order == Less,
        Sign::More => order == Greater,
        Sign::LessOrEqual => order != Greater,
        Sign::MoreOrEqual => order != Less,
        _ => return None,
    })
}

/// Half away from nothing, in the digits a program keeps: 2.675 is 2.68.
fn rounded(value: f64, places: f64) -> Option<Held> {
    if places.fract() != 0.0 || places.abs() > 15.0 {
        return None;
    }
    // Whole and small, as was just seen.
    let places = places as i32;
    let mut decimal = Decimal::of(value)?;
    decimal.times_ten(places);
    decimal.round(0);
    decimal.times_ten(-places);
    finite(decimal.plain().parse().ok()?)
}

#[cfg(test)]
#[path = "evaluate_tests.rs"]
mod tests;
