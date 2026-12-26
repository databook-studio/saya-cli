//! A file made here, read back by the reader: what was asked for is in it, and
//! the parts name each other as a program needs them to.

use super::*;
use crate::documents::note::sentences;
use crate::documents::reader::read;

fn made(kind: Kind, content: &str) -> Made {
    make(kind, content, false).expect("it is made")
}

/// The pages of a made file, and what the reader says of it.
fn back(kind: Kind, content: &str) -> (Vec<String>, Vec<String>) {
    let document = read(made(kind, content).bytes).expect("it is read");
    let notes = sentences(&document.notes, document.unit);
    (document.pages, notes)
}

#[test]
fn a_text_is_read_back_as_it_was_written() {
    let content = "# Report\n\nWe **grew** by 5 <b> & \"more\".\n\n## Points\n\n- one\n  - inner\n- two\n\n\
        3. third\n4. fourth\n\n| A | B |\n|---|---|\n| 1 | x\\|y |\n\nSee [terms](https://a.example/t?a=1&b=2).\n\n\
        ```\nlet x = 1;\n  y\n```\n\n> said\n\n1. again\n\nשלום עולם 😀 été";
    let (pages, notes) = back(Kind::Word, content);
    assert_eq!(
        pages.join("\n"),
        "# Report\n\nWe grew by 5 <b> & \"more\".\n\n## Points\n- one\n  - inner\n- two\n3. third\n4. fourth\n\n\
         | A | B |\n| 1 | x\\|y |\n\nSee terms <https://a.example/t?a=1&b=2>.\n\nlet x = 1;\n\n  y\n\nsaid\n\
         1. again\n\nשלום עולם 😀 été"
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn slides_are_read_back_with_their_notes() {
    let content = "# Our plan\n\nA short talk\n\n## First\n\n- one\n  1. inner\n  1. next\n- two\n\nNotes: say hello\n\n- slowly\n\n\
        ## Table\n\ntext\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\nafter\n\n---\n\nno title [x](https://a.example/)";
    let (pages, notes) = back(Kind::PowerPoint, content);
    assert_eq!(
        pages,
        [
            "# Our plan\nA short talk",
            "# First\n- one\n  1. inner\n  2. next\n- two\nNotes:\nsay hello\n- slowly",
            "# Table\ntext\n| A | B |\n| 1 | 2 |\nafter",
            "no title x <https://a.example/>",
        ]
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_slide_that_holds_too_much_goes_on_and_loses_nothing() {
    let points: String = (0..60)
        .map(|n| format!("- point {n} {}\n", "word ".repeat(12)))
        .collect();
    let rows: String = (0..60).map(|n| format!("| r{n} | x |\n")).collect();
    let long = "sentence and more. ".repeat(400);
    let content = format!(
        "# Start\n\n# Much\n\n{points}\nNotes: once\n\n# Rows\n\n| A | B |\n|--|--|\n{rows}\n# Long\n\n{long}"
    );
    let made = made(Kind::PowerPoint, &content);
    assert!(
        made.notes[0].starts_with("3 slides held more than fits"),
        "{:?}",
        made.notes
    );
    let pages = read(made.bytes).unwrap().pages;
    let whole = pages.join("\n");
    assert!((0..60).all(|n| whole.contains(&format!("point {n} ")) && whole.contains(&format!("| r{n} |"))));
    assert_eq!(whole.matches("sentence").count(), 400);
    assert_eq!(whole.matches("Notes:").count(), 1);
    assert!(pages[2].starts_with("# Much (2)"), "{}", pages[2]);
    let tables = pages.iter().filter(|page| page.starts_with("# Rows"));
    assert!(tables.clone().count() > 1 && tables.clone().all(|page| page.contains("| A | B |")));
}

#[test]
fn rows_are_read_back_with_their_addresses() {
    let content = "# Costs\n\n| Item | Sum | Day | Part |\n|---|---|---|---|\n| Rent | $1,200.50 | 2026-03-04 | 12.5% |\n\
        | 007 |  | =A1 | a<br>b |\n\n| x |\n# Second one\na line of text";
    let made = made(Kind::Excel, content);
    assert_eq!(
        made.holds,
        "sheets: Costs (5 rows, 4 columns); Second one (1 rows, 1 columns)"
    );
    assert!(
        made.notes[0].contains("1 cells that start with = were kept as text"),
        "{:?}",
        made.notes
    );
    let document = read(made.bytes).unwrap();
    assert_eq!(
        document.pages,
        [
            "Sheet \"Costs\", rows 1 to 5 of 5\nA1: Item | B1: Sum | C1: Day | D1: Part\n\
             A2: Rent | B2: $1,200.50 | C2: 2026-03-04 | D2: 12.5%\nA3: 007 | C3: =A1 | D3: a<br>b\nA5: x",
            "Sheet \"Second one\", rows 1 to 1 of 1\nA1: a line of text",
        ]
    );
}

#[test]
fn a_formula_is_one_only_when_it_is_asked_for() {
    let content = "# S\n| 2 |\n| =A1*2 |\n| '=A1 |\n| =IFS(A1>1,2) |";
    let made = make(Kind::Excel, content, true).unwrap();
    assert!(
        made.notes[0].ends_with("show none until then: S!A4"),
        "{:?}",
        made.notes
    );
    let page = read(made.bytes).unwrap().pages.remove(0);
    assert!(page.contains("A2: 4 (=A1*2)\nA3: =A1"), "{page}");
    // A preview shows what the file holds, an error as the error it is.
    let made = make(
        Kind::Excel,
        "| 0.5 | x_x0041_ |\n| =A1/0 | =A1=0.5 |\n| =IF(A1>1,1,B1) | =10^20 |",
        true,
    )
    .unwrap();
    assert!(made.notes.is_empty(), "{:?}", made.notes);
    let page = read(made.bytes).unwrap().pages.remove(0);
    assert!(page.contains("A2: #DIV/0! (=A1/0) | B2: TRUE (=A1=0.5)\nA3: x_x0041_ (=IF(A1>1,1,B1)) | B3: 100000000000000000000 (=10^20)"), "{page}");
    let wrong = make(Kind::Excel, "| =SUM(A1 |", true).unwrap_err();
    assert_eq!(
        wrong,
        "sheet Sheet1, cell A1: a ( in the formula is not closed"
    );
    assert!(
        make(Kind::Word, "x", true)
            .unwrap_err()
            .contains(".xlsx files only")
    );
}

/// Programs do not agree on built-in looks, nor on how a list counts on.
#[test]
fn a_slide_leaves_no_colour_and_no_number_to_a_program() {
    let content = "# T\n\n1. a\n2. b\n\n# U\n\n3. c\n4. d\n\n| H |\n|---|\n| x |\n| y |";
    let parts = parts(&made(Kind::PowerPoint, content).bytes);
    let slide = |number: usize| {
        let name = format!("ppt/slides/slide{number}.xml");
        &parts.iter().find(|(known, _)| *known == name).unwrap().1
    };
    assert!(!slide(1).contains("startAt"), "{}", slide(1));
    assert!(slide(2).contains("startAt=\"3\"") && slide(2).contains("startAt=\"4\""));
    assert!(!slide(2).contains("tableStyleId"));
    for cell in slide(2).split("<a:tc>").skip(1) {
        let (words, look) = cell.split_once("<a:tcPr>").unwrap();
        assert!(words.contains("<a:solidFill>"), "{words}");
        assert_eq!(
            look.split("</a:tcPr>")
                .next()
                .unwrap()
                .matches("<a:solidFill>")
                .count(),
            5
        );
    }
}

#[test]
fn a_sheet_name_excel_refuses_is_refused_here() {
    for (name, why) in [
        ("a/b", "takes none of"),
        ("x".repeat(32).as_str(), "31 letters"),
        ("'a", "starts or ends"),
        ("History", "keeps it"),
        ("One\n| 1 |\n# ONE", "another sheet has it"),
        ("a [b]", "takes none of"),
    ] {
        let said = make(Kind::Excel, &format!("# {name}\n| 1 |"), false).unwrap_err();
        assert!(said.contains(why), "{name}: {said}");
    }
}

#[test]
fn what_is_left_out_is_said() {
    let made = made(Kind::Word, "a\u{1}b\u{0}c ![a cat](cat.png)");
    assert_eq!(
        made.notes,
        [
            "pictures cannot be put in yet: 1 left out, each with its words in its place",
            "2 control characters were left out",
        ]
    );
    assert_eq!(
        read(made.bytes).unwrap().pages,
        ["abc [picture: a cat (cat.png)]"]
    );
    for kind in [Kind::Word, Kind::Excel, Kind::PowerPoint] {
        assert_eq!(make(kind, " \n\n", false).unwrap_err(), NOTHING);
    }
}

#[test]
fn a_name_tells_the_kind() {
    assert_eq!(Kind::of("a/b.DOCX"), Some(Kind::Word));
    for other in ["a.doc", "a.docm", "docx", "a", "a.xlsx.txt"] {
        assert_eq!(Kind::of(other), None, "{other}");
    }
}

/// The parts of a made file: their names and what they hold.
fn parts(bytes: &[u8]) -> Vec<(String, String)> {
    use std::io::Read as _;
    let mut parts = Vec::new();
    let mut at = 0;
    while bytes[at..].starts_with(b"PK\x03\x04") {
        let number = |from: usize| {
            u32::from_le_bytes(bytes[at + from..at + from + 4].try_into().unwrap()) as usize
        };
        let named = usize::from(bytes[at + 26]);
        let start = at + 30 + named;
        let name = String::from_utf8(bytes[at + 30..start].to_vec()).unwrap();
        let mut text = String::new();
        let packed = &bytes[start..start + number(18)];
        flate2::read::DeflateDecoder::new(packed)
            .read_to_string(&mut text)
            .unwrap();
        parts.push((name, text));
        at = start + number(18);
    }
    parts
}

/// Every part has a type, every relation leads to a part, and every relation a
/// part uses is stated. A program calls a file damaged where one is missing.
#[test]
fn the_parts_of_a_file_fit_together() {
    let content = "# A\n\n[x](https://a.example)\n\n1. n\n\nNotes: n\n\n## B\n\n| a | b |\n|---|---|\n| c |\n";
    for kind in [Kind::Word, Kind::PowerPoint, Kind::Excel] {
        let parts = parts(&made(kind, content).bytes);
        let find = |name: &str| {
            parts
                .iter()
                .find(|(known, _)| known == name)
                .map(|(_, text)| text)
        };
        let types = find("[Content_Types].xml").unwrap();
        for (name, text) in &parts {
            let mut reader = quick_xml::Reader::from_str(text);
            while !matches!(
                reader.read_event().expect("it is XML"),
                quick_xml::events::Event::Eof
            ) {}
            if !name.ends_with(".rels") && name != "[Content_Types].xml" {
                assert!(types.contains(&format!("PartName=\"/{name}\"")), "{name}");
            }
            let used: Vec<&str> = text
                .split("r:id=\"")
                .skip(1)
                .map(|rest| rest.split('"').next().unwrap())
                .collect();
            let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
            let related = find(&format!("{folder}/_rels/{file}.rels"))
                .cloned()
                .unwrap_or_default();
            for id in used {
                assert!(related.contains(&format!("Id=\"{id}\"")), "{name}: {id}");
            }
            for target in related.split("Target=\"").skip(1) {
                let (target, rest) = target.split_once('"').unwrap();
                if rest.starts_with(" TargetMode") {
                    continue;
                }
                let place = match target.strip_prefix("../") {
                    Some(up) => format!("{}/{up}", folder.rsplit_once('/').unwrap().0),
                    None => format!("{folder}/{target}"),
                };
                assert!(find(&place).is_some(), "{name} leads to {place}");
            }
        }
    }
}

proptest::proptest! {
    /// Whatever is written, the file is one that can be read back.
    #[test]
    fn any_content_makes_a_file_that_can_be_read(content in "(\\PC|\n|[#|*\\-`>\\[\\]()\u{0}-\u{1f}]){0,200}") {
        for kind in [Kind::Word, Kind::Excel, Kind::PowerPoint] {
            if let Ok(made) = make(kind, &content, false) {
                let read = read(made.bytes);
                proptest::prop_assert!(read.is_ok() || read == Err(crate::documents::Refusal::Empty), "{read:?}");
            }
        }
    }
}
