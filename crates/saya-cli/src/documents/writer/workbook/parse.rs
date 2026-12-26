//! A formula as a tree, as far as it is one that can be worked out here. What
//! is not known is no tree: it is left to the program that opens the file.

/// How deep brackets and signs may stand in each other.
const MAX_DEPTH: usize = 32;
/// The last column and row of a sheet, from 0.
const LAST_COLUMN: usize = 16_383;
const LAST_ROW: usize = 1_048_575;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Tree {
    Number(f64),
    Text(String),
    Truth(bool),
    /// One cell or a block of them.
    Cells(Block),
    Minus(Box<Tree>),
    Plus(Box<Tree>),
    Percent(Box<Tree>),
    Two(Sign, Box<Tree>, Box<Tree>),
    Call(Function, Vec<Tree>),
}

/// Cells of one sheet, both ends counted, from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Block {
    pub sheet: usize,
    pub from: (usize, usize),
    pub to: (usize, usize),
}

impl Block {
    pub(super) fn is_one(&self) -> bool {
        self.from == self.to
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sign {
    Add,
    Subtract,
    Times,
    Over,
    Power,
    Equal,
    Unequal,
    Less,
    More,
    LessOrEqual,
    MoreOrEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Function {
    Sum,
    Average,
    Min,
    Max,
    Count,
    CountA,
    Round,
    If,
}

/// The signs by how tightly they hold, the loosest first. A longer one stands
/// before the one it begins with.
const LEVELS: [&[(&str, Sign)]; 4] = [
    &[
        ("<>", Sign::Unequal),
        ("<=", Sign::LessOrEqual),
        (">=", Sign::MoreOrEqual),
        ("<", Sign::Less),
        (">", Sign::More),
        ("=", Sign::Equal),
    ],
    &[("+", Sign::Add), ("-", Sign::Subtract)],
    &[("*", Sign::Times), ("/", Sign::Over)],
    &[("^", Sign::Power)],
];

/// The tree of a formula on sheet `here`, or `None`.
pub(super) fn parse(formula: &str, here: usize, sheets: &[&str]) -> Option<Tree> {
    let mut reading = Reading {
        rest: formula,
        here,
        sheets,
        depth: 0,
    };
    let tree = reading.level(0)?;
    reading.rest.trim().is_empty().then_some(tree)
}

struct Reading<'f> {
    rest: &'f str,
    here: usize,
    sheets: &'f [&'f str],
    depth: usize,
}

impl<'f> Reading<'f> {
    fn take(&mut self, sign: &str) -> bool {
        let rest = self.rest.trim_start();
        let Some(after) = rest.strip_prefix(sign) else {
            return false;
        };
        self.rest = after;
        true
    }

    /// Signs of one tightness, from left to right: `2^3^2` is 64 here.
    fn level(&mut self, at: usize) -> Option<Tree> {
        let Some(signs) = LEVELS.get(at) else {
            return self.signed();
        };
        let mut tree = self.level(at + 1)?;
        while let Some((_, sign)) = signs.iter().find(|(text, _)| self.take(text)) {
            let right = self.level(at + 1)?;
            tree = Tree::Two(*sign, Box::new(tree), Box::new(right));
        }
        Some(tree)
    }

    /// A sign before a value holds tighter than any between two: `-2^2` is 4.
    fn signed(&mut self) -> Option<Tree> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        let tree = if self.take("-") {
            Tree::Minus(Box::new(self.signed()?))
        } else if self.take("+") {
            Tree::Plus(Box::new(self.signed()?))
        } else {
            let mut tree = self.value()?;
            while self.take("%") {
                tree = Tree::Percent(Box::new(tree));
            }
            tree
        };
        self.depth -= 1;
        Some(tree)
    }

    fn value(&mut self) -> Option<Tree> {
        if self.take("(") {
            let inside = self.level(0)?;
            return self.take(")").then_some(inside);
        }
        self.rest = self.rest.trim_start();
        match self.rest.chars().next()? {
            '"' => self.text(),
            '0'..='9' | '.' => self.number(),
            _ => self.named(),
        }
    }

    fn text(&mut self) -> Option<Tree> {
        let mut text = String::new();
        let mut letters = self.rest.char_indices().skip(1).peekable();
        while let Some((at, letter)) = letters.next() {
            if letter != '"' {
                text.push(letter);
            } else if letters.next_if(|(_, next)| *next == '"').is_some() {
                text.push('"');
            } else {
                self.rest = &self.rest[at + 1..];
                return Some(Tree::Text(text));
            }
        }
        None
    }

    fn number(&mut self) -> Option<Tree> {
        let end = self.rest.find(|c: char| !(c.is_ascii_digit() || c == '.'));
        let (digits, rest) = self.rest.split_at(end.unwrap_or(self.rest.len()));
        // `1E5` and `1:3` are more than the digits.
        if rest.starts_with(|c: char| c.is_alphanumeric() || c == ':') {
            return None;
        }
        self.rest = rest;
        Some(Tree::Number(digits.parse().ok()?))
    }

    /// A function, a truth, or cells.
    fn named(&mut self) -> Option<Tree> {
        let word = self.word();
        if self.rest.starts_with('(') {
            return self.call(&word.to_ascii_uppercase());
        }
        match word.to_ascii_uppercase().as_str() {
            "TRUE" => return Some(Tree::Truth(true)),
            "FALSE" => return Some(Tree::Truth(false)),
            _ => {}
        }
        let (sheet, first) = if word.is_empty() && self.rest.starts_with('\'') {
            let (name, rest) = quoted(self.rest)?;
            self.rest = rest.strip_prefix('!')?;
            (self.sheet(&name)?, self.word())
        } else if let Some(rest) = self.rest.strip_prefix('!') {
            self.rest = rest;
            (self.sheet(word)?, self.word())
        } else {
            (self.here, word)
        };
        let one = address(first)?;
        let other = if let Some(rest) = self.rest.strip_prefix(':') {
            self.rest = rest;
            address(self.word())?
        } else {
            one
        };
        // `A1(` and `A1!` are no cells.
        if self.rest.starts_with(['(', '!', ':', '.']) {
            return None;
        }
        Some(Tree::Cells(Block {
            sheet,
            from: (one.0.min(other.0), one.1.min(other.1)),
            to: (one.0.max(other.0), one.1.max(other.1)),
        }))
    }

    fn word(&mut self) -> &'f str {
        let rest = self.rest;
        let end = rest.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$' | '.')));
        let (word, rest) = rest.split_at(end.unwrap_or(rest.len()));
        self.rest = rest;
        word
    }

    fn sheet(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.sheets
            .iter()
            .position(|sheet| sheet.to_lowercase() == name)
    }

    fn call(&mut self, name: &str) -> Option<Tree> {
        let (function, values) = match name {
            "SUM" => (Function::Sum, 1..=255),
            "AVERAGE" => (Function::Average, 1..=255),
            "MIN" => (Function::Min, 1..=255),
            "MAX" => (Function::Max, 1..=255),
            "COUNT" => (Function::Count, 1..=255),
            "COUNTA" => (Function::CountA, 1..=255),
            "ROUND" => (Function::Round, 2..=2),
            "IF" => (Function::If, 2..=3),
            _ => return None,
        };
        self.take("(");
        self.depth += 1;
        let mut given = vec![self.level(0)?];
        while self.take(",") {
            given.push(self.level(0)?);
        }
        self.depth -= 1;
        (self.take(")") && values.contains(&given.len())).then_some(Tree::Call(function, given))
    }
}

/// A name in `' '`, and what follows it.
fn quoted(rest: &str) -> Option<(String, &str)> {
    let mut name = String::new();
    let mut letters = rest.char_indices().skip(1).peekable();
    while let Some((at, letter)) = letters.next() {
        if letter != '\'' {
            name.push(letter);
        } else if letters.next_if(|(_, next)| *next == '\'').is_some() {
            name.push('\'');
        } else {
            return Some((name, &rest[at + 1..]));
        }
    }
    None
}

/// The row and the column of `$B$7`, from 0.
fn address(word: &str) -> Option<(usize, usize)> {
    let word = word.strip_prefix('$').unwrap_or(word);
    let letters = word.bytes().take_while(u8::is_ascii_alphabetic).count();
    if !(1..=3).contains(&letters) {
        return None;
    }
    let column = word[..letters].bytes().fold(0, |column, letter| {
        column * 26 + usize::from(letter.to_ascii_uppercase() - b'A') + 1
    }) - 1;
    let row = &word[letters..];
    let row = row.strip_prefix('$').unwrap_or(row);
    let digits = !row.is_empty() && row.len() <= 7 && row.bytes().all(|b| b.is_ascii_digit());
    let row = row
        .parse::<usize>()
        .ok()
        .filter(|_| digits)?
        .checked_sub(1)?;
    (column <= LAST_COLUMN && row <= LAST_ROW).then_some((row, column))
}
