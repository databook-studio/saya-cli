//! The sheets of an Excel file, each cell with its address, as it was saved.
//! Nothing is worked out: a formula is given with the result the file holds.

mod beside;
mod code;
mod number;
mod sheet;
mod strings;
mod styles;
mod write;

use super::Read;
use super::blocks::{lose, one_line};
use super::package::{Package, Relations};
use super::xml::{Bad, Token};
use crate::documents::limits::MAX_TEXT_BYTES;
use crate::documents::{Loss, Note, Refusal, Unit};
use beside::People;
use sheet::{Book, Sheet};
use strings::Strings;
use styles::Styles;

/// Room for the lines that name a sheet, which are not counted as they come.
const KEPT_FOR_HEADINGS: usize = 256 * 1024;
/// The most names of cells told.
const MAX_NAMES: usize = 200;

/// A sheet as the workbook lists it.
struct Listed {
    name: String,
    hidden: bool,
    id: String,
}

#[derive(Default)]
struct Workbook {
    sheets: Vec<Listed>,
    /// Names given to cells and numbers, which formulas use.
    names: Vec<String>,
    from_1904: bool,
}

pub(super) fn read(package: &Package<'_>, main: &str) -> Result<Read, Refusal> {
    let relations = package.relations(main).map_err(|_| package.broken())?;
    let workbook = workbook(package, main).map_err(|_| package.broken())?;
    let mut lost: Vec<Loss> = Vec::new();
    let styles = match relations.of("styles").first() {
        Some(part) => package.xml(part).and_then(Styles::read),
        None => Ok(Styles::default()),
    };
    let strings = match relations.of("sharedStrings").first() {
        Some(part) => package.xml(part).and_then(Strings::read),
        None => Ok(Strings::default()),
    };
    if styles.is_err() || strings.as_ref().is_ok_and(|strings| strings.broken) {
        lose(&mut lost, Loss::Damaged);
    }
    package.still_small()?;
    let book = Book {
        styles: styles.unwrap_or_default(),
        strings: strings.map_err(|_| package.broken())?,
        from_1904: workbook.from_1904,
        people: People::read(package, &relations),
    };
    let others = relations.of("externalLink");
    for part in &others {
        package.tick_related(part);
    }
    if !others.is_empty() {
        lose(&mut lost, Loss::OtherFiles(others.len()));
    }
    let mut sheets = sheets(package, &relations, &workbook, &book)?;
    if !workbook.names.is_empty()
        && let Some(first) = sheets.first_mut()
    {
        first.head.push(names(&workbook.names));
    }
    let read_letters: usize = sheets.iter().map(|sheet| sheet.letters).sum();
    let damaged = sheets
        .iter()
        .any(|sheet| sheet.losses.contains(&Loss::Damaged));
    if read_letters == 0 && damaged {
        return Err(Refusal::Broken);
    }
    let pictures = sheets.iter().map(|sheet| sheet.pictures).sum();
    let (pages, mut notes) = write::parts(sheets);
    notes.extend(lost.into_iter().map(|loss| Note { page: None, loss }));
    Ok(Read {
        unit: Unit::Rows,
        pages,
        notes,
        letters: read_letters,
        pictures,
    })
}

fn workbook(package: &Package<'_>, main: &str) -> Result<Workbook, Bad> {
    let mut xml = package.xml(main)?;
    let mut read = Workbook::default();
    loop {
        match xml.next()? {
            Token::Open(tag) => match tag.name() {
                "workbookPr" => read.from_1904 = tag.is("date1904"),
                "sheet" => read.sheets.push(Listed {
                    name: tag.get("name").unwrap_or_default(),
                    hidden: tag.get("state").is_some_and(|state| state != "visible"),
                    id: tag.relation("id").unwrap_or_default(),
                }),
                "definedName" => {
                    let name = tag.get("name").unwrap_or_default();
                    // The program's own, such as the area that is printed.
                    let own = name.starts_with("_xl") || tag.is("hidden");
                    drop(tag);
                    let meaning = xml.text()?;
                    if !own && read.names.len() <= MAX_NAMES {
                        read.names
                            .push(one_line(&format!("{name} = {}", meaning.trim())));
                    }
                }
                _ => {}
            },
            Token::End => return Ok(read),
            _ => {}
        }
    }
}

fn names(names: &[String]) -> String {
    let more = if names.len() > MAX_NAMES {
        "; and more"
    } else {
        ""
    };
    let told = &names[..names.len().min(MAX_NAMES)];
    format!("Names: {}{more}", told.join("; "))
}

/// Reads the sheets, the smallest first, each with an even share of the room
/// that is left: a long one takes nothing from the short ones.
fn sheets(
    package: &Package<'_>,
    relations: &Relations,
    workbook: &Workbook,
    book: &Book,
) -> Result<Vec<Sheet>, Refusal> {
    let mut order: Vec<usize> = (0..workbook.sheets.len()).collect();
    let part = |at: usize| {
        relations
            .inside(&workbook.sheets[at].id)
            .unwrap_or_default()
    };
    order.sort_by_key(|at| package.size(part(*at)));
    let names: usize = workbook.names.iter().map(|name| name.len() + 2).sum();
    let mut room = (MAX_TEXT_BYTES - KEPT_FOR_HEADINGS).saturating_sub(names);
    let mut left = order.len();
    let mut read: Vec<(usize, Sheet)> = Vec::new();
    for at in order {
        let listed = &workbook.sheets[at];
        let kind = relations
            .get(&listed.id)
            .map_or("", |found| found.kind.as_str());
        let mut sheet = Sheet::called(one_line(&listed.name), listed.hidden);
        if kind == "xlMacrosheet" {
            sheet.losses.push(Loss::Macros);
        }
        sheet.read(package, part(at), book, room / left.max(1));
        package.still_small()?;
        room = room.saturating_sub(sheet.bytes());
        left -= 1;
        read.push((at, sheet));
    }
    read.sort_by_key(|(at, _)| *at);
    Ok(read.into_iter().map(|(_, sheet)| sheet).collect())
}
