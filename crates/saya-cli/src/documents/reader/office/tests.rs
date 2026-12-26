//! What a person reads in an Office file is what is read here, and what is
//! passed over is said.

use super::fixtures::{File, deck, excel, p, shape, slide, word, word_part};
use super::read;
use crate::documents::note::sentences;
use crate::documents::{Document, Unit};

mod slides;
mod words;
mod workbook;

fn document(file: &File) -> Document {
    read(&file.bytes()).expect("the file is read")
}

/// The whole text of a file and what is said of it.
fn told(file: &File) -> (String, Vec<String>) {
    let document = document(file);
    let notes = sentences(&document.notes, document.unit);
    (document.pages.join("\n---\n"), notes)
}

#[test]
fn each_kind_says_what_its_pages_are() {
    let sheet = "<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData>";
    let units = [
        document(&word(&p("text"))).unit,
        document(&excel(&[("One", "visible", sheet)], "")).unit,
        document(&deck(&[&shape("", &["text"])])).unit,
    ];
    assert_eq!(units, [Unit::Stretch, Unit::Rows, Unit::Slide]);
}

#[test]
fn a_part_of_no_known_kind_is_counted() {
    let file = word(&p("text"))
        .with(
            "word/document.xml",
            "r9",
            "newThing",
            "word/new.xml",
            "<x/>",
        )
        .part("word/media/lost.png", "png")
        .part("word/embeddings/book.bin", "x")
        .with("word/document.xml", "r8", "theme", "word/theme.xml", "<x/>");
    let (_, notes) = told(&file);
    assert_eq!(
        notes,
        [
            "in the document, 1 picture was not read",
            "files packed inside the document were not read",
            "in the document, 1 part of the file is of a kind that is not read",
        ]
    );
}

#[test]
fn macros_are_named_and_not_read() {
    let kind = "application/vnd.ms-word.document.macroEnabled.main+xml";
    let file = super::fixtures::word_of(&p("text"), kind)
        .part(
            "word/vbaProject.bin",
            older(&["VBA", "Module1", "dir", "ThisDocument", "_VBA_PROJECT"]),
        )
        .typed_as(
            "word/vbaProject.bin",
            "application/vnd.ms-office.vbaProject",
        );
    let (text, notes) = told(&file);
    assert_eq!(
        text,
        "[macros in this file, not run: Module1, ThisDocument]\ntext"
    );
    assert_eq!(
        notes,
        ["the document holds macros: they were not run and not read"]
    );
}

/// An older container that lists these names.
pub(super) fn older(names: &[&str]) -> Vec<u8> {
    let mut out = vec![0u8; 512];
    out[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    out[30] = 9;
    // The table of sectors is the first one, the list of names begins after.
    out[76..80].copy_from_slice(&0u32.to_le_bytes());
    out[48..52].copy_from_slice(&1u32.to_le_bytes());
    let sectors = names.len().div_ceil(4);
    let mut table = vec![0xFFu8; 512];
    for at in 1..sectors {
        let next = u32::try_from(at + 1).unwrap();
        table[4 * at..4 * at + 4].copy_from_slice(&next.to_le_bytes());
    }
    table[4 * sectors..4 * sectors + 4].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
    out.extend(table);
    for at in 0..sectors * 4 {
        let mut entry = vec![0u8; 128];
        if let Some(name) = names.get(at) {
            let units: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            entry[..units.len()].copy_from_slice(&units);
            entry[64] = u8::try_from(units.len() + 2).unwrap();
            entry[66] = 2;
        }
        out.extend(entry);
    }
    out
}
