//! Files made to mislead, to swell or to break a reader.

use proptest::prelude::*;

use super::fixtures::{File, container, deck, excel, p, shape, word, word_part};
use super::read;
use crate::documents::limits::{MAX_NOTES, MAX_PAGES, MAX_TEXT_BYTES};
use crate::documents::note::sentences;
use crate::documents::{Loss, Refusal, Unit};

const MAIN: &str = "word/document.xml";

fn refused(file: &File) -> Refusal {
    read(&file.bytes()).expect_err("it is refused")
}

fn text(file: &File) -> String {
    read(&file.bytes()).expect("it is read").pages.join("\n")
}

#[test]
fn a_part_that_defines_entities_is_not_read() {
    let bomb = "<!DOCTYPE w:document [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;\">\
        <!ENTITY f SYSTEM \"file:///etc/hosts\">]>";
    let body = word_part("document", &p("&b;&f;"));
    let main = body.replace("<w:document", &format!("{bomb}<w:document"));
    let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
    assert_eq!(
        refused(&File::new(MAIN, kind).part(MAIN, main)),
        Refusal::Broken
    );
    // And a name nobody defined is damage, not a letter.
    assert_eq!(refused(&word(&p("&nobody;"))), Refusal::Broken);
}

#[test]
fn addresses_outside_the_file_are_words_and_nothing_else() {
    let body = "<w:p><w:hyperlink r:id=\"l\"><w:r><w:t>see</w:t></w:r></w:hyperlink>\
        <w:r><w:drawing><a:blip r:link=\"p\"/></w:drawing></w:r></w:p>";
    let mut file = word(body).link(MAIN, "l", "file:///etc/passwd");
    file.related(MAIN, "p", "image", "http://127.0.0.1:9/pixel.png");
    file.related("", "t", "attachedTemplate", "http://127.0.0.1:9/t.dotm");
    assert_eq!(text(&file), "see <file:///etc/passwd>[picture]");
}

#[test]
fn relations_that_lead_out_or_in_a_circle_end() {
    let mut file = word(
        "<w:p><w:hyperlink r:id=\"o\"><w:r><w:t>text</w:t></w:r></w:hyperlink>\
        <w:r><w:drawing><c:chart r:id=\"c\"/></w:drawing></w:r></w:p>",
    )
    .with(MAIN, "c", "chart", "word/c.xml", "<c/>")
    .part("../../outside.xml", "<x/>")
    .part("/etc/passwd", "x");
    file.related(MAIN, "o", "header", "../../../outside.xml");
    file.related("word/c.xml", "back", "chart", MAIN);
    file.related(MAIN, "self", "chart", "word/c.xml");
    let read = read(&file.bytes()).unwrap();
    assert_eq!(read.pages, ["text[chart]"]);
    assert!(
        read.notes
            .iter()
            .any(|note| note.loss == Loss::OtherParts(2)),
        "{:?}",
        read.notes
    );
}

#[test]
fn deep_nesting_ends_where_it_must_and_keeps_what_came_before() {
    let nested = |depth: usize| {
        let open = "<w:tbl><w:tr><w:tc>".repeat(depth);
        let close = "</w:tc></w:tr></w:tbl>".repeat(depth);
        word(&format!("{}{open}{}{close}", p("before"), p("deep")))
    };
    assert!(text(&nested(200)).contains("deep"));
    let read = read(&nested(5_000).bytes()).unwrap();
    assert_eq!(read.pages, ["before"]);
    assert_eq!(read.notes[0].loss, Loss::Damaged);
}

#[test]
fn numbers_out_of_all_measure_are_held() {
    let far = "<sheetData><row r=\"1048576\"><c r=\"XFD1048576\"><v>1</v></c></row>\
        <row r=\"4294967295\"><c r=\"A99999999999\"><v>2</v></c><c r=\"&lt;script&gt;\"><v>3</v></c></row>\
        <row r=\"-1\"><c t=\"s\"><v>99999999999999999999</v></c><c s=\"4294967296\"><v>1e999</v></c></row>\
        </sheetData><cols><col min=\"1\" max=\"4294967295\" hidden=\"1\"/></cols>";
    let written = text(&excel(&[("S", "visible", far)], ""));
    assert!(written.contains("XFD1048576: 1"), "{written}");
    assert!(
        written.contains("A4294967295: 2 | B4294967295: 3"),
        "{written}"
    );
    let wide = "<w:tbl><w:tr><w:tc><w:tcPr><w:gridSpan w:val=\"4000000000\"/></w:tcPr>\
        <w:p><w:pPr><w:outlineLvl w:val=\"77\"/><w:numPr><w:ilvl w:val=\"99\"/><w:numId w:val=\"1\"/></w:numPr>\
        </w:pPr><w:r><w:t>x</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    assert!(text(&word(wide)).len() < 300);
    let far = shape("", &["x"]).replace(
        "<a:p>",
        "<a:p><a:pPr lvl=\"4000000000\"><a:buAutoNum startAt=\"4294967295\"/></a:pPr>",
    );
    assert!(text(&deck(&[&(far.clone() + &far)])).contains('x'));
}

#[test]
fn cells_by_the_hundred_thousand_that_hold_nothing_are_nothing() {
    let empty = "<c r=\"A1\" s=\"1\"/>".repeat(100_000);
    let sheet =
        format!("<sheetData><row r=\"1\">{empty}<c r=\"B1\"><v>5</v></c></row></sheetData>");
    assert_eq!(
        text(&excel(&[("S", "visible", &sheet)], "")),
        "Sheet \"S\", rows 1 to 1 of 1\nB1: 5"
    );
}

#[test]
fn more_text_or_more_slides_than_fit_are_refused() {
    let long = p(&"word ".repeat(1_000)).repeat(450);
    assert_eq!(refused(&word(&long)), Refusal::TooMuchText);
    let slide = shape("", &["x"]);
    assert_eq!(
        refused(&deck(&vec![slide.as_str(); MAX_PAGES + 1])),
        Refusal::TooManyPages
    );
}

#[test]
fn another_file_in_the_same_container_is_no_document() {
    let other = container(
        &[super::fixtures::Packed::of(
            "mimetype",
            b"application/epub+zip",
        )],
        &[],
    );
    assert_eq!(read(&other).unwrap_err(), Refusal::OtherKind);
    let mut inside = word(&p("text")).part("word/embeddings/inner.zip", &other);
    inside.related(MAIN, "e", "package", "word/embeddings/inner.zip");
    let read = read(&inside.bytes()).unwrap();
    assert_eq!(
        sentences(&read.notes, Unit::Stretch),
        ["files packed inside the document were not read"]
    );
}

#[test]
fn older_and_locked_files_are_refused_with_what_to_do() {
    use super::tests::older;
    for (names, why) in [
        (
            &["Root Entry", "EncryptionInfo", "EncryptedPackage"][..],
            Refusal::Password,
        ),
        (
            &["Root Entry", "1Table", "x", "y", "z", "WordDocument"],
            Refusal::OldOffice,
        ),
        (&["Workbook"], Refusal::OldOffice),
        (&["PowerPoint Document"], Refusal::OldOffice),
        (&["Something"], Refusal::OtherKind),
    ] {
        assert_eq!(read(&older(names)).unwrap_err(), why, "{names:?}");
    }
    assert!(
        Refusal::OldOffice
            .to_string()
            .contains("save the document as .docx")
    );
    assert_eq!(
        read(&older(&["Workbook"])[..100]).unwrap_err(),
        Refusal::OtherKind
    );
    let binary = File::new(
        "xl/workbook.bin",
        "application/vnd.ms-excel.sheet.binary.macroEnabled.main",
    )
    .part("xl/workbook.bin", "x");
    assert_eq!(refused(&binary), Refusal::OldOffice);
}

fn whole() -> Vec<File> {
    let sheet = "<sheetData><row r=\"1\"><c r=\"A1\"><f>B1</f><v>1</v></c></row></sheetData>";
    vec![
        word(&(p("first") + "<w:tbl><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>" + &p("last"))),
        excel(&[("S", "visible", sheet)], ""),
        deck(&[&shape("title", &["one"]), &shape("body", &["two"])]),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    /// Whatever is changed in a file, reading it ends, within the bounds.
    #[test]
    fn a_changed_file_never_breaks_the_reader(kind in 0usize..3, at: prop::sample::Index, to: u8) {
        let mut bytes = whole()[kind].bytes();
        let at = at.index(bytes.len());
        bytes[at] = to;
        if let Ok(document) = read(&bytes) {
            prop_assert!(document.pages.iter().map(String::len).sum::<usize>() <= MAX_TEXT_BYTES);
            prop_assert!(document.notes.len() <= MAX_NOTES);
        }
    }

    /// The same inside a part, where no sum gives the change away.
    #[test]
    fn a_changed_part_never_breaks_the_reader(kind in 0usize..3, part: prop::sample::Index, at: prop::sample::Index, to in prop::sample::select(b"<>/\"&;=\0 a9\xFF".to_vec())) {
        let file = &whole()[kind];
        let mut packed = file.packed();
        let part = part.index(packed.len());
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::DeflateDecoder::new(&packed[part].body[..]), &mut data).unwrap();
        let at = at.index(data.len());
        data[at] = to;
        packed[part] = super::fixtures::Packed::of(&packed[part].name, &data);
        let _ = read(&container(&packed, &[]));
    }
}
