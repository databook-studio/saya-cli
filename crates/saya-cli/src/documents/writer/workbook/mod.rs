//! A workbook from tables of rows. A cell is a number, a day or a share of a
//! hundred where it is written as one and nothing is lost by it; else it is
//! the text it is.

mod cell;
mod evaluate;
mod formula;
mod names;
mod parse;
mod shown;

use super::markdown::{cells, is_divider};
use super::package::{Package, Relations, escaped};
use super::{Made, NOTHING};
use cell::{Look, Looks, MAX_WIDTH, Value};
use evaluate::Held;

const MAIN: &str = "xl/workbook.xml";
const NAMESPACE: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELATED: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// The most columns and rows the format holds.
const MAX_COLUMNS: usize = 16_384;
const MAX_ROWS: usize = 1_048_576;
/// The most letters the program keeps in one cell.
const MAX_CELL: usize = 32_767;

/// The most letters side by side that can be read on one printed page.
const MAX_PRINTED: usize = 180;
/// The most cells without a result that are named.
const MOST_NAMED: usize = 20;

/// One sheet as it is written down.
#[derive(Debug, Default)]
struct Sheet {
    name: String,
    /// Its rows, and whether each names the columns below it.
    rows: Vec<(Vec<String>, bool)>,
}

pub(super) fn make(content: &str, formulas: bool) -> Result<Made, String> {
    let sheets = sheets(content)?;
    let known: Vec<&str> = sheets.iter().map(|sheet| sheet.name.as_str()).collect();
    let mut looks = Looks::default();
    let mut package = Package::default();
    let mut relations = Relations::default();
    let (mut listed, mut told) = (String::new(), Vec::new());
    let mut tables = Vec::new();
    for sheet in &sheets {
        tables.push(values(sheet, formulas, &known)?);
    }
    let held = (tables.iter())
        .map(|rows| {
            let row = |row: &Vec<Value>| row.iter().map(Value::held).collect();
            rows.iter().map(row).collect()
        })
        .collect();
    let mut results = evaluate::results(&held, &known);
    let mut shown = shown::Shown::new(&tables, &known);
    let mut waiting = Vec::new();
    for (at, (sheet, rows)) in sheets.iter().zip(&tables).enumerate() {
        let mut result = |row: usize, column: usize| {
            let result = results.remove(&(at, row, column));
            let look = shown.look((at, row, column), result.as_ref());
            if result.is_none() {
                let address = names::address(row, column);
                waiting.push(format!("{}!{address}", sheet.name));
            }
            (result, look)
        };
        let body = write(rows, &mut result, &mut looks);
        let name = format!("worksheets/sheet{}.xml", at + 1);
        package.add(&format!("xl/{name}"), "spreadsheetml.worksheet", &body);
        let id = relations.to("worksheet", &name);
        listed.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{}\" r:id=\"{id}\"/>",
            escaped(&sheet.name),
            at + 1
        ));
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        told.push(format!(
            "{} ({} rows, {columns} columns)",
            sheet.name,
            rows.len()
        ));
    }
    relations.to("styles", "styles.xml");
    package.add("xl/styles.xml", "spreadsheetml.styles", &looks.xml());
    // Every result is worked out again when a program opens the file.
    let main = format!(
        "<workbook xmlns=\"{NAMESPACE}\" xmlns:r=\"{RELATED}\"><sheets>{listed}</sheets>\
         <calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/></workbook>"
    );
    package.add(MAIN, "spreadsheetml.sheet.main", &main);
    package.relate(MAIN, &relations);
    let bytes = package.finish(MAIN).ok_or("the workbook is too large")?;
    let mut notes = Vec::new();
    if !waiting.is_empty() {
        let more = match waiting.len().saturating_sub(MOST_NAMED) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        waiting.truncate(MOST_NAMED);
        notes.push(format!(
            "these cells get their result when a spreadsheet program opens the file, and show \
             none until then: {}{more}",
            waiting.join(", ")
        ));
    }
    let texts: usize = (sheets.iter().flat_map(|sheet| &sheet.rows))
        .flat_map(|(cells, _)| cells)
        .filter(|cell| cell.len() > 1 && cell.starts_with('='))
        .count();
    if !formulas && texts > 0 {
        notes.push(format!(
            "{texts} cells that start with = were kept as text; `formulas` makes them formulas"
        ));
    }
    Ok(Made {
        bytes,
        holds: format!("sheets: {}", told.join("; ")),
        notes,
    })
}

/// A `# name` line starts a sheet and `|` lines are its rows. An empty line
/// between two tables is an empty row; other text is a row of one cell, so
/// that nothing written is left out.
fn sheets(content: &str) -> Result<Vec<Sheet>, String> {
    let mut sheets: Vec<Sheet> = Vec::new();
    let mut gap = false;
    for line in content.lines().map(str::trim) {
        if line.is_empty() {
            gap = true;
            continue;
        }
        let heading = line.trim_start_matches('#');
        if heading.len() < line.len() && heading.starts_with(' ') {
            sheets.push(Sheet {
                name: heading.trim().to_owned(),
                rows: Vec::new(),
            });
            gap = false;
            continue;
        }
        if sheets.is_empty() {
            sheets.push(Sheet {
                name: "Sheet1".to_owned(),
                rows: Vec::new(),
            });
        }
        let Some(sheet) = sheets.last_mut() else {
            continue;
        };
        let row = if line.starts_with('|') && line.len() > 1 {
            cells(line)
        } else {
            vec![line.to_owned()]
        };
        if is_divider(&row)
            && line.starts_with('|')
            && let Some((_, named)) = sheet.rows.last_mut().filter(|_| !gap)
        {
            *named = true;
            continue;
        }
        if gap && !sheet.rows.is_empty() {
            sheet.rows.push((Vec::new(), false));
        }
        gap = false;
        sheet.rows.push((row, false));
    }
    if sheets.iter().all(|sheet| sheet.rows.is_empty()) {
        return Err(NOTHING.to_owned());
    }
    names::check(sheets.iter().map(|sheet| sheet.name.as_str()))?;
    Ok(sheets)
}

/// What each cell of a sheet holds, or the first that cannot be written.
fn values(sheet: &Sheet, formulas: bool, known: &[&str]) -> Result<Vec<Vec<Value>>, String> {
    let columns = sheet.rows.iter().map(|(row, _)| row.len()).max();
    let columns = columns.unwrap_or(0);
    if columns > MAX_COLUMNS || sheet.rows.len() > MAX_ROWS {
        return Err(format!(
            "sheet {}: Excel takes {MAX_COLUMNS} columns and {MAX_ROWS} rows",
            sheet.name
        ));
    }
    let mut rows = Vec::new();
    for (at, (row, named)) in sheet.rows.iter().enumerate() {
        let mut values = Vec::new();
        for (column, text) in row.iter().enumerate() {
            let wrong = |why: &str| {
                let address = names::address(at, column);
                format!("sheet {}, cell {address}: {why}", sheet.name)
            };
            if text.encode_utf16().count() > MAX_CELL {
                return Err(wrong(&format!("Excel keeps {MAX_CELL} letters in a cell")));
            }
            values.push(if *named {
                Value::text(text, true)
            } else if let Some(formula) = text.strip_prefix('=').filter(|_| formulas) {
                let (formula, look) = shown::stated(formula).map_err(|why| wrong(&why))?;
                let formula = formula::checked(formula, known).map_err(|why| wrong(&why))?;
                Value::Formula(formula, look)
            } else {
                Value::of(text)
            });
        }
        rows.push(values);
    }
    Ok(rows)
}

/// The sheet as the format writes it. `result` gives what a formula comes to
/// and how that is shown.
fn write(
    rows: &[Vec<Value>],
    result: &mut impl FnMut(usize, usize) -> (Option<Held>, Look),
    looks: &mut Looks,
) -> String {
    let mut widths: Vec<usize> = Vec::new();
    let mut body = String::new();
    for (at, row) in rows.iter().enumerate() {
        body.push_str(&format!("<row r=\"{}\">", at + 1));
        widths.resize(widths.len().max(row.len()), 0);
        for (column, value) in row.iter().enumerate() {
            widths[column] = widths[column].max(value.width());
            let address = names::address(at, column);
            let result = match value {
                Value::Formula(..) => Some(result(at, column)),
                _ => None,
            };
            body.push_str(&value.xml(&address, result.as_ref(), looks));
        }
        body.push_str("</row>");
    }
    let wide: String = (widths.iter().enumerate())
        .map(|(at, width)| {
            let width = (width + 2).clamp(9, MAX_WIDTH + 2);
            let at = at + 1;
            format!("<col min=\"{at}\" max=\"{at}\" width=\"{width}\" customWidth=\"1\"/>")
        })
        .collect();
    let wide = if wide.is_empty() {
        wide
    } else {
        format!("<cols>{wide}</cols>")
    };
    // Printed, all columns stand on one page, unless they get too small to read.
    let across: usize = widths.iter().map(|width| width + 2).sum();
    let (fits, page) = if across <= MAX_PRINTED {
        (
            "<sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>",
            "<pageSetup orientation=\"landscape\" fitToWidth=\"1\" fitToHeight=\"0\"/>",
        )
    } else {
        ("", "")
    };
    format!(
        "<worksheet xmlns=\"{NAMESPACE}\">{fits}{wide}<sheetData>{body}</sheetData>{page}</worksheet>"
    )
}
