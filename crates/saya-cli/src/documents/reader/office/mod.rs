//! The text of a Word, Excel or PowerPoint file, in parts.
//!
//! All three are a container of XML parts. Each reader follows the relations
//! from the main part, writes what a person would read, and counts what it
//! passes over. Nothing in a file is run, and no address in it is opened.

mod blocks;
mod diagram;
mod excel;
mod math;
mod ole;
mod package;
mod shapes;
mod slides;
mod word;
mod xml;
mod zip;

use package::Package;
use zip::Archive;

use crate::documents::limits::{MAX_MACRO_BYTES, MAX_PAGES, MAX_TEXT_BYTES};
use crate::documents::{Document, Loss, Note, Refusal, Unit};

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod hostile_tests;
#[cfg(test)]
mod tests;

/// The most macro modules named.
const NAMED_MODULES: usize = 40;

/// Whether the file is in one of the containers Office uses.
pub(super) fn is_one(bytes: &[u8]) -> bool {
    zip::is_one(bytes) || ole::is_one(bytes)
}

pub(super) fn read(bytes: &[u8]) -> Result<Document, Refusal> {
    if ole::is_one(bytes) {
        return Err(older(bytes));
    }
    let archive = Archive::open(bytes)?;
    let Some(package) = Package::open(&archive)? else {
        return Err(Refusal::OtherKind);
    };
    let relations = package.relations("").map_err(|_| package.broken())?;
    let mains = relations.of("officeDocument");
    let Some(main) = mains.first().filter(|main| package.has(main)) else {
        return Err(Refusal::OtherKind);
    };
    let kind = package.kind(main);
    let told = |words: &[&str]| words.iter().any(|word| kind.contains(word));
    let mut read = if told(&["sheet.binary"]) {
        return Err(Refusal::OldOffice);
    } else if told(&["wordprocessingml", "ms-word"]) {
        word::read(&package, main)?
    } else if told(&["spreadsheetml", "ms-excel"]) {
        excel::read(&package, main)?
    } else if told(&["presentationml", "ms-powerpoint"]) {
        slides::read(&package, main)?
    } else {
        return Err(Refusal::OtherKind);
    };
    macros(&package, &mut read);
    finish(&package, read)
}

/// An older container: a new document behind a password, or an old document.
fn older(bytes: &[u8]) -> Refusal {
    let names = ole::names(bytes);
    let holds = |wanted: &[&str]| names.iter().any(|name| wanted.contains(&name.as_str()));
    if holds(&["EncryptedPackage"]) {
        Refusal::Password
    } else if holds(&["WordDocument", "Workbook", "Book", "PowerPoint Document"]) {
        Refusal::OldOffice
    } else {
        Refusal::OtherKind
    }
}

/// What a reader made of a file.
struct Read {
    unit: Unit,
    pages: Vec<String>,
    notes: Vec<Note>,
    /// The letters that come from the file, and not from the marks written here.
    letters: usize,
    /// Pictures met on the way.
    pictures: usize,
}

/// Macros are named and never run: a person should know that a file has some.
fn macros(package: &Package<'_>, read: &mut Read) {
    let mut names = Vec::new();
    let mut any = false;
    for part in package.of_kind("vbaproject") {
        any = true;
        let whole = package.whole(&part, MAX_MACRO_BYTES);
        names.extend(ole::modules(&whole.unwrap_or_default()));
    }
    if !any {
        return;
    }
    read.notes.push(Note {
        page: None,
        loss: Loss::Macros,
    });
    let more = names.len().saturating_sub(NAMED_MODULES);
    names.truncate(NAMED_MODULES);
    if let Some(first) = read.pages.first_mut()
        && !names.is_empty()
    {
        let more = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        let line = format!(
            "[macros in this file, not run: {}{more}]\n",
            names.join(", ")
        );
        first.insert_str(0, &line);
    }
}

fn finish(package: &Package<'_>, read: Read) -> Result<Document, Refusal> {
    let Read {
        unit,
        pages,
        mut notes,
        letters,
        pictures,
    } = read;
    package.still_small()?;
    let left = package.left();
    if letters == 0 {
        let pictures = pictures > 0 || left.iter().any(|loss| matches!(loss, Loss::Pictures(_)));
        return Err(if pictures {
            Refusal::Scanned
        } else {
            Refusal::Empty
        });
    }
    if pages.len() > MAX_PAGES {
        return Err(Refusal::TooManyPages);
    }
    if pages.iter().map(String::len).sum::<usize>() > MAX_TEXT_BYTES {
        return Err(Refusal::TooMuchText);
    }
    notes.extend(left.into_iter().map(|loss| Note { page: None, loss }));
    Ok(Document { unit, pages, notes })
}

fn letters(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}
