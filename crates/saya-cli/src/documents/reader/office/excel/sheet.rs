//! One sheet, read row by row. A sheet can hold more than can be given: the
//! rows that fit are kept, and the others are counted.

use std::collections::BTreeMap;

use super::super::blocks::{lose, one_line};
use super::super::letters;
use super::super::package::{Package, Relations};
use super::super::xml::{Bad, Tag, Token, Xml};
use super::beside::{self, People};
use super::code::Format;
use super::number::shown;
use super::strings::{Strings, unescaped};
use super::styles::Styles;
use crate::documents::Loss;

/// What all sheets of a workbook share.
pub(super) struct Book {
    pub styles: Styles,
    pub strings: Strings,
    pub from_1904: bool,
    pub people: People,
}

#[derive(Debug, Default)]
pub(super) struct Sheet {
    pub name: String,
    pub hidden: bool,
    /// What is said of the sheet before its rows, and after them.
    pub head: Vec<String>,
    pub tail: Vec<String>,
    /// Each row that holds something, by its number.
    pub rows: Vec<(u32, String)>,
    pub losses: Vec<Loss>,
    pub letters: usize,
    pub pictures: usize,
    held: usize,
    room: usize,
    /// The first and the last row there was no room for.
    left_out: Option<(u32, u32)>,
}

/// A cell while it is read.
#[derive(Debug, Default)]
struct Cell {
    address: String,
    row: u32,
    column: u32,
    kind: String,
    style: usize,
    value: String,
    formula: Option<String>,
    /// The formula is one of a group, written out in the first of them.
    group: Option<u32>,
}

#[derive(Default)]
struct Rows {
    row: u32,
    line: String,
    hidden: bool,
    cell: Option<Cell>,
    /// The row holds something and there is no room left to say what.
    passed: bool,
    column: u32,
    /// Where the text now read belongs.
    into: Into,
    groups: BTreeMap<u32, String>,
    /// Remarks by address, until their cell is met.
    remarks: BTreeMap<String, String>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Into {
    #[default]
    Nothing,
    Value,
    Formula,
}

impl Sheet {
    pub(super) fn called(name: String, hidden: bool) -> Self {
        Self {
            name,
            hidden,
            ..Self::default()
        }
    }

    pub(super) fn bytes(&self) -> usize {
        self.held
    }

    /// The last row that holds something, kept or not.
    pub(super) fn last_row(&self) -> Option<u32> {
        let kept = self.rows.last().map(|(row, _)| *row);
        self.left_out.map(|(_, to)| to).max(kept)
    }

    pub(super) fn read(&mut self, package: &Package<'_>, part: &str, book: &Book, room: usize) {
        self.room = room;
        let Ok(relations) = package.relations(part) else {
            return lose(&mut self.losses, Loss::Damaged);
        };
        let mut rows = Rows::default();
        match beside::remarks(package, &relations, &book.people) {
            Ok(remarks) => rows.remarks = remarks,
            Err(Bad) => lose(&mut self.losses, Loss::Damaged),
        }
        let read = package
            .xml(part)
            .and_then(|mut xml| self.rows(&mut xml, &mut rows, &relations, book));
        if read.is_err() {
            self.end_row(&mut rows);
            lose(&mut self.losses, Loss::Damaged);
        }
        for (address, remark) in std::mem::take(&mut rows.remarks) {
            self.letters += letters(&remark);
            self.after(format!("{address}: {remark}"));
        }
        self.drawing(package, &relations);
        if let Some((from, to)) = self.left_out {
            lose(&mut self.losses, Loss::Rows { from, to });
        }
    }

    fn rows(
        &mut self,
        xml: &mut Xml<'_>,
        rows: &mut Rows,
        relations: &Relations,
        book: &Book,
    ) -> Result<(), Bad> {
        let (mut merged, mut columns, mut links) = (Vec::new(), Vec::new(), Vec::new());
        loop {
            match xml.next()? {
                Token::Open(tag) => match tag.name() {
                    "row" => {
                        rows.row = tag.number("r").unwrap_or(rows.row.saturating_add(1));
                        rows.hidden = tag.is("hidden");
                        rows.column = 0;
                    }
                    // With no room left a row is only counted, which is quick.
                    "v" | "is" if self.left_out.is_some() => rows.passed = true,
                    "c" if self.left_out.is_some() => {}
                    "c" => rows.cell = Some(rows.cell(&tag)),
                    "v" | "t" if rows.cell.is_some() => rows.into = Into::Value,
                    "f" => rows.formula(&tag),
                    "rPh" => {
                        xml.pass()?;
                    }
                    "col" if tag.is("hidden") => {
                        let ends = (tag.number("min"), tag.number("max"));
                        if let (Some(from), Some(to)) = ends {
                            columns.push((from, to));
                        }
                    }
                    "mergeCell" => merged.extend(tag.get("ref")),
                    "hyperlink" => {
                        let id = tag.relation("id").unwrap_or_default();
                        if let (Some(at), Some(to)) = (tag.get("ref"), relations.outside(&id)) {
                            links.push(format!("{at} <{}>", one_line(to)));
                        }
                    }
                    "sparkline" => lose(&mut self.losses, Loss::Charts(1)),
                    _ => {}
                },
                Token::Text(text) => rows.write(&text),
                Token::Close(tag) => match tag.name() {
                    "v" | "t" | "f" => rows.into = Into::Nothing,
                    "c" => self.end_cell(rows, book),
                    "row" => self.end_row(rows),
                    _ => {}
                },
                Token::Nothing => {}
                Token::End => break,
            }
        }
        self.told_first("Hidden columns", &beside::columns(&columns));
        self.told_first("Merged cells", &merged);
        for link in links {
            self.after(format!("Link: {link}"));
        }
        Ok(())
    }

    fn end_cell(&mut self, rows: &mut Rows, book: &Book) {
        let Some(cell) = rows.cell.take() else { return };
        let remark = rows.remarks.remove(&cell.address);
        let value = self.value(&cell, book);
        let formula = rows.told(&cell);
        if value.is_none() && formula.is_none() && remark.is_none() {
            return;
        }
        if formula.is_some() && value.is_none() && cell.kind != "str" {
            let place = Loss::Unsaved {
                number: 1,
                row: cell.row,
                column: cell.column,
            };
            lose(&mut self.losses, place);
        }
        let value = value.or_else(|| formula.is_some().then(|| "(no saved result)".to_owned()));
        let said = [value, formula, remark];
        let words: Vec<&str> = said.iter().flatten().map(String::as_str).collect();
        // Once there is no room, the rest is only counted.
        if rows.line.len() <= self.room {
            if !rows.line.is_empty() {
                rows.line.push_str(" | ");
            }
            rows.line
                .push_str(&format!("{}: {}", cell.address, words.join(" ")));
        }
    }

    /// The value of a cell as it is shown, or `None` for an empty one.
    fn value(&mut self, cell: &Cell, book: &Book) -> Option<String> {
        let text = match cell.kind.as_str() {
            "s" => match cell
                .value
                .trim()
                .parse()
                .ok()
                .and_then(|at| book.strings.get(at))
            {
                Some(text) => unescaped(text),
                None => {
                    lose(&mut self.losses, Loss::Damaged);
                    "\u{FFFD}".to_owned()
                }
            },
            "b" => if cell.value.trim() == "0" {
                "FALSE"
            } else {
                "TRUE"
            }
            .to_owned(),
            "str" | "inlineStr" => unescaped(&cell.value),
            "e" | "d" => cell.value.clone(),
            _ if cell.value.trim().is_empty() => return None,
            _ => {
                let format: &Format = book.styles.get(cell.style);
                shown(&cell.value, format, book.from_1904)
            }
        };
        (!text.trim().is_empty()).then(|| one_line(&text))
    }

    fn end_row(&mut self, rows: &mut Rows) {
        let line = std::mem::take(&mut rows.line);
        if line.is_empty() && !std::mem::take(&mut rows.passed) {
            return;
        }
        self.letters += letters(&line);
        let line = if rows.hidden {
            format!("(hidden row) {line}")
        } else {
            line
        };
        if self.left_out.is_none() && self.held + line.len() < self.room {
            self.held += line.len() + 1;
            self.rows.push((rows.row, line));
        } else {
            let (from, to) = self.left_out.unwrap_or((rows.row, rows.row));
            self.left_out = Some((from.min(rows.row), to.max(rows.row)));
        }
    }

    /// One line before the rows, of as many entries as are read with ease.
    fn told_first(&mut self, what: &str, entries: &[String]) {
        const MOST: usize = 100;
        if entries.is_empty() {
            return;
        }
        let more = match entries.len().saturating_sub(MOST) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        let line = format!(
            "{what}: {}{more}",
            entries[..entries.len().min(MOST)].join(", ")
        );
        self.held += line.len();
        self.head.push(line);
    }

    /// A line after the rows, while there is room.
    fn after(&mut self, line: String) {
        if self.held + line.len() < self.room {
            self.held += line.len() + 1;
            self.tail.push(line);
        } else {
            lose(&mut self.losses, Loss::NoRoom(1));
        }
    }

    fn drawing(&mut self, package: &Package<'_>, relations: &Relations) {
        let drawn = beside::drawing(package, relations);
        self.pictures += drawn.pictures;
        for loss in drawn.losses {
            lose(&mut self.losses, loss);
        }
        self.letters += drawn.letters;
        for line in drawn.lines {
            self.after(format!("On the sheet: {}", one_line(&line)));
        }
    }
}

impl Rows {
    fn cell(&mut self, tag: &Tag<'_>) -> Cell {
        let stated = tag.get("r").filter(|address| beside::is_address(address));
        let column = stated
            .as_deref()
            .map_or(self.column.saturating_add(1), beside::column_of);
        self.column = column;
        Cell {
            address: stated
                .unwrap_or_else(|| format!("{}{}", beside::column_name(column), self.row)),
            row: self.row,
            column,
            kind: tag.get("t").unwrap_or_default(),
            style: tag.number("s").unwrap_or(0),
            ..Cell::default()
        }
    }

    fn formula(&mut self, tag: &Tag<'_>) {
        if let Some(cell) = &mut self.cell {
            cell.formula = Some(String::new());
            cell.group = tag.number("si");
            self.into = Into::Formula;
        }
    }

    fn write(&mut self, text: &str) {
        let Some(cell) = &mut self.cell else { return };
        match (self.into, &mut cell.formula) {
            (Into::Value, _) => cell.value.push_str(text),
            (Into::Formula, Some(formula)) => formula.push_str(text),
            _ => {}
        }
    }

    /// The formula of a cell in words, when it has one.
    fn told(&mut self, cell: &Cell) -> Option<String> {
        let formula = cell.formula.as_deref()?.trim();
        if !formula.is_empty() {
            if let Some(group) = cell.group {
                self.groups.insert(group, cell.address.clone());
            }
            // Newer functions have a longer name in the file than a person sees.
            let formula = formula.replace("_xlfn.", "").replace("_xlws.", "");
            return Some(format!("(={})", one_line(&formula)));
        }
        let first = cell.group.and_then(|group| self.groups.get(&group));
        Some(first.map_or_else(
            || "(a formula)".to_owned(),
            |first| format!("(formula as in {first})"),
        ))
    }
}
