//! Letters a file names by their shape.

use super::fixtures::{build, stream};
use crate::documents::reader::read;
use crate::documents::{Document, Loss, Note, Refusal};

/// A page of `lines`, each given as it is read and drawn from its end, in a
/// font whose own table names every glyph.
fn document(lines: &[&str]) -> Result<Document, Refusal> {
    let code = |c: char| format!("<{:04X}>", c as u32 & 0xffff);
    let units = |c: char| -> String {
        let units = c.encode_utf16(&mut [0; 2]).to_vec();
        units.iter().map(|unit| format!("{unit:04X}")).collect()
    };
    let mut content = String::from("BT /F2 10 Tf 0 800 Td ");
    for line in lines {
        let shown: String = line.chars().rev().map(code).collect();
        content.push_str(&format!("0 -14 Td [{shown}] TJ "));
    }
    content.push_str("ET");
    let mut used: Vec<char> = lines.iter().flat_map(|line| line.chars()).collect();
    used.sort_unstable();
    used.dedup();
    let named: String = used
        .iter()
        .map(|c| format!("{}<{}>\n", code(*c), units(*c)))
        .collect();
    let table = format!(
        "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
         1 begincodespacerange <0000><FFFF> endcodespacerange\n\
         {} beginbfchar\n{named}endbfchar\nendcmap end end",
        used.len()
    );
    let made = build(&[&content], "")
        .changed(4, "/DescendantFonts", "/ToUnicode 90 0 R/DescendantFonts")
        .with(90, stream("", table.as_bytes()));
    read(made.bytes())
}

/// "A page about the city", then alef and a shape that cannot follow it.
#[test]
fn shapes_are_read_as_letters_and_wrong_ones_are_still_told() {
    let whole = "\u{febb}\u{fed4}\u{fea4}\u{fe94} \u{fecb}\u{fee6} \u{627}\u{fedf}\u{fee4}\u{62f}\u{fbff}\u{fee8}\u{fe94}";
    let read = document(&[whole]).expect("it reads");
    assert_eq!(read.pages, ["صفحة عن المدينة"]);
    let turned = Note {
        page: Some(1),
        loss: Loss::RightToLeft,
    };
    assert_eq!(read.notes, std::slice::from_ref(&turned));

    let read = document(&[whole, "\u{627}\u{fe8e}"]).expect("it reads");
    assert_eq!(read.pages, ["صفحة عن المدينة\nاا"]);
    let wrong = Note {
        page: Some(1),
        loss: Loss::WrongLetters(1),
    };
    assert_eq!(read.notes, [wrong, turned]);
}

/// One shape may stand for a whole phrase: the limit is on what is given out.
#[test]
fn text_that_grows_past_the_limit_is_refused() {
    let line = "\u{fdfa}".repeat(1000);
    let lines = vec![line.as_str(); 80];
    assert_eq!(document(&lines), Err(Refusal::TooMuchText));
}

/// Whatever stands on it, a page with right-to-left words is never given
/// without the note, and a page with one such word never with it.
#[test]
fn a_page_of_right_to_left_words_always_carries_the_note() {
    let noted = |lines: &[&str]| {
        let read = document(lines).expect("it reads");
        read.notes.iter().any(|note| note.loss == Loss::RightToLeft)
    };
    let english = "An English line that goes on for quite a while";
    for words in [
        "شكرا جزيلا",
        "\u{feb7}\u{fedc}\u{fead}\u{627} \u{62c}\u{fea9}\u{627}",
        "תודה רבה",
        "\u{fb2a}לום לכם",
        "بسیار خوب",
        "\u{710}\u{712}\u{713} \u{715}\u{717}",
        "\u{10800}\u{10801}\u{10802} \u{10803}\u{10805}",
    ] {
        assert!(noted(&[words]), "{words}");
        let mut lines = vec![english; 40];
        lines.push(words);
        assert!(noted(&lines), "{words}");
    }
    // Words without spaces between them are still words.
    assert!(noted(&["السلامعليكمورحمةاللهوبركاته"]));
    assert!(!noted(&[english, "a man named محمد who came"]));
    assert!(!noted(&[english]));
}
