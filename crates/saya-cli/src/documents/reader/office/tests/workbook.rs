//! Excel files.

use super::{File, deck, document, excel, shape, told};

const MAIN: &str = "xl/workbook.xml";
const SHEET: &str = "xl/worksheets/sheet1.xml";

fn rows(rows: &str) -> String {
    format!("<sheetData>{rows}</sheetData>")
}

fn styled(file: File) -> File {
    let styles = "<styleSheet><numFmts><numFmt numFmtId=\"164\" formatCode=\"[$€-407]#,##0.00\"/></numFmts>\
        <cellStyleXfs><xf numFmtId=\"9\"/></cellStyleXfs><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/>\
        <xf numFmtId=\"10\"/><xf numFmtId=\"164\"/></cellXfs></styleSheet>";
    let strings = "<sst><si><t>Rent</t></si><si><r><t>Rich </t></r><r><t>text</t></r>\
        <rPh><t>said</t></rPh></si><si><t>two\nlines</t></si></sst>";
    file.with(MAIN, "st", "styles", "xl/styles.xml", styles)
        .with(MAIN, "ss", "sharedStrings", "xl/sharedStrings.xml", strings)
}

#[test]
fn cells_have_their_address_their_saved_value_and_their_formula() {
    let sheet = rows(
        "<row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"s\"><v>1</v></c>\
         <c r=\"D1\" t=\"s\"><v>2</v></c></row>\
         <row r=\"3\"><c r=\"A3\" s=\"1\"><v>46085</v></c><c r=\"B3\" s=\"2\"><v>0.125</v></c>\
         <c r=\"C3\" s=\"3\"><v>1234.5</v></c><c r=\"D3\"><v>0.30000000000000004</v></c></row>\
         <row r=\"4\"><c r=\"A4\"><f>SUM(D3:D3)</f><v>0.3</v></c><c r=\"B4\"><f>1+1</f></c>\
         <c r=\"C4\" t=\"b\"><v>1</v></c><c r=\"D4\" t=\"e\"><v>#REF!</v></c>\
         <c r=\"E4\" t=\"inlineStr\"><is><t>=not a formula</t></is></c></row>\
         <row r=\"5\"><c r=\"A5\"><f t=\"shared\" si=\"0\" ref=\"A5:A6\">B5*2</f><v>2</v></c><c r=\"B5\" s=\"1\"/></row>\
         <row r=\"6\"><c r=\"A6\"><f t=\"shared\" si=\"0\"/><v>4</v></c></row>",
    );
    let (text, notes) = told(&styled(excel(&[("Costs", "visible", &sheet)], "")));
    assert_eq!(
        text,
        "Sheet \"Costs\", rows 1 to 6 of 6\n\
         A1: Rent | B1: Rich text | D1: two<br>lines\n\
         A3: 2026-03-04 | B3: 12.50% | C3: €1,234.50 | D3: 0.3\n\
         A4: 0.3 (=SUM(D3:D3)) | B4: (no saved result) (=1+1) | C4: TRUE | D4: #REF! | E4: =not a formula\n\
         A5: 2 (=B5*2)\n\
         A6: 4 (formula as in A5)"
    );
    assert_eq!(
        notes,
        ["Sheet Costs, B4: 1 formula has no result saved in the file"]
    );
}

#[test]
fn every_sheet_is_named_and_what_is_hidden_is_said() {
    let shown = format!(
        "<cols><col min=\"2\" max=\"3\" hidden=\"1\"/></cols>{}<mergeCells><mergeCell ref=\"A1:C1\"/></mergeCells>",
        rows("<row r=\"1\" hidden=\"1\"><c r=\"A1\"><v>7</v></c></row>")
    );
    let file = excel(
        &[
            ("Shown", "visible", &shown),
            ("Kept", "veryHidden", &rows("")),
            ("A &amp; B", "hidden", &shown),
        ],
        "<definedNames><definedName name=\"Rate\">0.19</definedName>\
         <definedName name=\"_xlnm.Print_Area\">x</definedName></definedNames>",
    );
    let (text, _) = told(&file);
    let same = "Hidden columns: B:C\nMerged cells: A1:C1\n(hidden row) A1: 7";
    assert_eq!(
        text,
        format!(
            "Sheet \"Shown\", rows 1 to 1 of 1\nHidden columns: B:C\nMerged cells: A1:C1\nNames: Rate = 0.19\n\
             (hidden row) A1: 7\n---\nSheet \"Kept\" (hidden), no cell holds anything\n---\n\
             Sheet \"A & B\" (hidden), rows 1 to 1 of 1\n{same}"
        )
    );
}

#[test]
fn remarks_links_and_drawings_are_with_their_sheet() {
    let sheet = format!(
        "{}<hyperlinks><hyperlink ref=\"A1\" r:id=\"l\"/></hyperlinks><drawing r:id=\"d\"/>\
         <extLst><x14:sparkline><f>A1</f></x14:sparkline></extLst>",
        rows("<row r=\"1\"><c r=\"A1\"><v>1</v></c></row>")
    );
    let remarks = "<comments><authors><author>Ann</author></authors><commentList>\
        <comment ref=\"A1\" authorId=\"0\"><text><r><t>why </t></r><r><t>one?</t></r></text></comment>\
        <comment ref=\"C9\" authorId=\"0\"><text><t>later</t></text></comment></commentList></comments>";
    let drawing = "<xdr:wsDr xmlns:xdr=\"x\" xmlns:a=\"a\" xmlns:c=\"c\" xmlns:r=\"r\"><xdr:sp><xdr:txBody><a:p>\
        <a:r><a:t>Look here</a:t></a:r></a:p></xdr:txBody></xdr:sp><c:chart r:id=\"c\"/></xdr:wsDr>";
    let file = excel(&[("S", "visible", &sheet)], "")
        .link(SHEET, "l", "https://a.example/")
        .with(SHEET, "r", "comments", "xl/comments1.xml", remarks)
        .with(SHEET, "d", "drawing", "xl/drawings/drawing1.xml", drawing)
        .with(
            "xl/drawings/drawing1.xml",
            "c",
            "chart",
            "xl/charts/chart1.xml",
            "<c/>",
        )
        .with(
            MAIN,
            "x",
            "externalLink",
            "xl/externalLinks/externalLink1.xml",
            "<x/>",
        );
    let (text, notes) = told(&file);
    assert_eq!(
        text,
        "Sheet \"S\", rows 1 to 1 of 1\nA1: 1 [comment, Ann: why one?]\nLink: A1 <https://a.example/>\n\
         C9: [comment, Ann: later]\nOn the sheet: Look here\nOn the sheet: [chart]"
    );
    assert_eq!(
        notes,
        [
            "in the document, 1 other file is named by formulas and not opened",
            "Sheet S: 2 charts were not read",
        ]
    );
}

#[test]
fn a_sheet_too_long_says_which_rows_were_left_out_and_starves_no_other() {
    let long: String = (1..=60_000)
        .map(|row| {
            format!(
                "<row r=\"{row}\"><c r=\"A{row}\" t=\"inlineStr\"><is><t>{}</t></is></c></row>",
                "x".repeat(60)
            )
        })
        .collect();
    let short = rows("<row r=\"1\"><c r=\"A1\"><v>42</v></c></row>");
    let file = excel(
        &[
            ("Long", "visible", &rows(&long)),
            ("Short", "visible", &short),
        ],
        "",
    );
    let document = document(&file);
    let notes = crate::documents::note::told(&document);
    let last = document.pages.last().unwrap();
    assert!(
        last.contains("Sheet \"Short\"") && last.contains("A1: 42"),
        "{last}"
    );
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with("Sheet Long, rows ") && notes[0].contains(" to 60000: not read"),
        "{notes:?}"
    );
    assert!(document.pages[0].starts_with("Sheet \"Long\", rows 1 to "));
    assert!(
        document.pages[0]
            .lines()
            .next()
            .unwrap()
            .ends_with("of 60000")
    );
    assert!(document.pages.len() <= crate::documents::limits::MAX_PAGES);
}

#[test]
fn an_empty_deck_and_an_empty_book_hold_nothing() {
    use crate::documents::Refusal;
    let empty = excel(&[("S", "visible", &rows(""))], "").bytes();
    assert_eq!(super::read(&empty).unwrap_err(), Refusal::Empty);
    let pictures = deck(&["<p:pic><a:blip r:embed=\"i\"/></p:pic>"]).bytes();
    assert_eq!(super::read(&pictures).unwrap_err(), Refusal::Scanned);
    let empty = deck(&[&shape("title", &[""])]).bytes();
    assert_eq!(super::read(&empty).unwrap_err(), Refusal::Empty);
}

/// Each note says where to look: never a part, which is nothing a person sees.
#[test]
fn what_was_not_read_is_said_by_sheet_and_cell() {
    let formula = |cell: &str| format!("<c r=\"{cell}\"><f>1+1</f></c>");
    let one = rows(&format!("<row r=\"6\">{}</row>", formula("C6")));
    let two = rows(&format!(
        "<row r=\"2\">{}{}</row>",
        formula("AB2"),
        formula("AC2")
    ));
    let sheets = [("Forecast", "visible", &*one), ("Q1, plan", "hidden", &two)];
    let (_, notes) = told(&excel(&sheets, ""));
    assert_eq!(
        notes,
        [
            "Sheet Forecast, C6: 1 formula has no result saved in the file",
            "Sheet Q1, plan, from AB2 on: 2 formulas have no result saved in the file",
        ]
    );
}
