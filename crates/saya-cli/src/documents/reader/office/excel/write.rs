//! The sheets as parts of text: each names its sheet and the rows it holds.

use super::super::blocks::notes;
use super::sheet::Sheet;
use crate::documents::limits::MAX_PAGES;
use crate::documents::{Loss, Note};

/// About what one part of a sheet holds. A larger workbook has larger parts,
/// so that none has too many.
const PART_BYTES: usize = 4_000;

pub(super) fn parts(sheets: Vec<Sheet>) -> (Vec<String>, Vec<Note>) {
    let whole: usize = sheets.iter().map(Sheet::bytes).sum();
    let target = PART_BYTES.max(whole / (MAX_PAGES / 2));
    let mut pages = Vec::new();
    let mut losses: Vec<Vec<Loss>> = Vec::new();
    for sheet in sheets {
        let called = if sheet.hidden { " (hidden)" } else { "" };
        let title = format!("Sheet \"{}\"{called}", sheet.name);
        let last = sheet.last_row();
        let mut head = sheet.head;
        let mut rows = sheet.rows.into_iter().peekable();
        loop {
            let mut body: Vec<String> = std::mem::take(&mut head);
            let mut size: usize = body.iter().map(String::len).sum();
            let first = rows.peek().map(|(row, _)| *row);
            let mut to = None;
            // The first row alone can be larger than a part.
            while let Some((row, line)) =
                rows.next_if(|(_, line)| to.is_none() || size + line.len() <= target)
            {
                size += line.len();
                to = Some(row);
                body.push(line);
            }
            let title = match (first, to, last) {
                (Some(first), Some(to), Some(last)) => {
                    format!("{title}, rows {first} to {to} of {last}")
                }
                _ => format!("{title}, no cell holds anything"),
            };
            if rows.peek().is_none() {
                body.extend(sheet.tail.iter().cloned());
            }
            body.insert(0, title);
            pages.push(body.join("\n"));
            losses.push(Vec::new());
            if rows.peek().is_none() {
                break;
            }
        }
        if let Some(lost) = losses.last_mut() {
            *lost = sheet.losses;
        }
    }
    (pages, notes(losses))
}
