//! What was not read of a workbook, said by the sheet and the cell or the rows.

use super::{Loss, about_document, shortened, what};
use crate::documents::Document;

/// The losses of a workbook, by sheet: a part is nothing a person sees there.
pub(super) fn about_sheets(document: &Document) -> Vec<String> {
    // What is said of the whole comes first, as for other documents.
    let (whole, sheets): (Vec<_>, Vec<_>) =
        (document.notes.iter()).partition(|note| note.page.is_none());
    let said = whole.into_iter().chain(sheets).map(|note| {
        let page = note
            .page
            .and_then(|page| document.pages.get(page.checked_sub(1)?));
        let Some(sheet) = page.map(|page| sheet_of(page)) else {
            return about_document(note.loss);
        };
        match note.loss {
            Loss::Unsaved {
                number,
                row,
                column,
            } => {
                let cell = format!("{}{row}", column_name(column));
                match number {
                    1 => format!("{sheet}, {cell}: {}", what(note.loss, false)),
                    _ => format!("{sheet}, from {cell} on: {}", what(note.loss, false)),
                }
            }
            Loss::Rows { from, to } => {
                format!("{sheet}, rows {from} to {to}: not read, there is no room")
            }
            loss => format!("{sheet}: {}", what(loss, false)),
        }
    });
    let mut said: Vec<String> = said.collect();
    said.dedup();
    shortened(said)
}

/// The most of a sheet's name a sentence shows.
const SHEET_CHARS: usize = 40;

/// The sheet a part of a workbook is of, from the line it begins with.
fn sheet_of(page: &str) -> String {
    let title = page.lines().next().unwrap_or_default();
    let end = title.rfind("\", ").or_else(|| title.rfind("\" (hidden), "));
    let name = (end.map(|end| &title[..end]).unwrap_or(title)).trim_start_matches("Sheet \"");
    let name = crate::render::one_line(name);
    let cut = if name.chars().count() > SHEET_CHARS {
        "…"
    } else {
        ""
    };
    let name: String = name.chars().take(SHEET_CHARS).collect();
    format!("Sheet {name}{cut}")
}

/// A column by its number (from 1) as a sheet calls it.
pub(crate) fn column_name(mut column: u32) -> String {
    let mut name = Vec::new();
    while column > 0 {
        column -= 1;
        name.push(b'A' + u8::try_from(column % 26).unwrap_or(0));
        column /= 26;
    }
    name.reverse();
    String::from_utf8(name).unwrap_or_default()
}
