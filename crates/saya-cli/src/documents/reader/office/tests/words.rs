//! Word files.

use super::{File, document, p, told, word, word_part};

const MAIN: &str = "word/document.xml";

fn styled(body: &str) -> File {
    let styles = "<w:style w:styleId=\"H1\"><w:name w:val=\"heading 1\"/></w:style>\
        <w:style w:styleId=\"Mine\"><w:name w:val=\"Mine\"/><w:basedOn w:val=\"H2\"/></w:style>\
        <w:style w:styleId=\"H2\"><w:name w:val=\"heading 2\"/></w:style>\
        <w:style w:styleId=\"Entry\"><w:name w:val=\"List Bullet\"/>\
        <w:pPr><w:numPr><w:numId w:val=\"2\"/></w:numPr></w:pPr></w:style>\
        <w:style w:styleId=\"Secret\"><w:name w:val=\"Secret\"/><w:rPr><w:vanish/></w:rPr></w:style>";
    let level = |at: u8, format: &str, text: &str| {
        format!(
            "<w:lvl w:ilvl=\"{at}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/>\
             <w:lvlText w:val=\"{text}\"/></w:lvl>"
        )
    };
    let numbering = format!(
        "<w:abstractNum w:abstractNumId=\"5\">{}{}</w:abstractNum>\
         <w:abstractNum w:abstractNumId=\"6\">{}</w:abstractNum>\
         <w:num w:numId=\"1\"><w:abstractNumId w:val=\"5\"/></w:num>\
         <w:num w:numId=\"2\"><w:abstractNumId w:val=\"6\"/></w:num>\
         <w:num w:numId=\"3\"><w:abstractNumId w:val=\"5\"/><w:lvlOverride w:ilvl=\"0\">\
         <w:startOverride w:val=\"4\"/></w:lvlOverride></w:num>",
        level(0, "decimal", "%1."),
        level(1, "lowerLetter", "%1.%2)"),
        level(0, "bullet", "\u{F0B7}"),
    );
    word(body)
        .with(
            MAIN,
            "r1",
            "styles",
            "word/styles.xml",
            word_part("styles", styles),
        )
        .with(
            MAIN,
            "r2",
            "numbering",
            "word/numbering.xml",
            word_part("numbering", &numbering),
        )
}

fn with(properties: &str, text: &str) -> String {
    format!("<w:p><w:pPr>{properties}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>")
}

fn entry(list: u8, level: u8, text: &str) -> String {
    with(
        &format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{list}\"/></w:numPr>"),
        text,
    )
}

#[test]
fn headings_and_lists_keep_their_place_and_their_numbers() {
    let body = [
        with("<w:pStyle w:val=\"H1\"/>", "Terms"),
        with("<w:pStyle w:val=\"Mine\"/>", "Scope"),
        entry(1, 0, "first"),
        entry(1, 1, "inner"),
        entry(1, 1, "next inner"),
        entry(1, 0, "second"),
        with("<w:pStyle w:val=\"Entry\"/>", "a point"),
        entry(3, 0, "goes on at four"),
        entry(0, 0, "in no list"),
    ]
    .concat();
    let (text, notes) = told(&styled(&body));
    assert_eq!(
        text,
        "# Terms\n\n## Scope\n1. first\n  1.a) inner\n  1.b) next inner\n2. second\n- a point\n\
         4. goes on at four\n\nin no list"
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_table_is_rows_of_cells() {
    let cell = |more: &str, text: &str| {
        format!(
            "<w:tc><w:tcPr>{more}</w:tcPr>{}{}</w:tc>",
            p(text),
            p("b|c")
        )
    };
    let row = |cells: String| format!("<w:tr>{cells}</w:tr>");
    let inner = format!(
        "<w:tbl>{}</w:tbl>",
        row(format!("<w:tc>{}</w:tc>", p("in")))
    );
    let body = format!(
        "<w:tbl>{}{}<w:tr><w:trPr><w:del/></w:trPr><w:tc>{}</w:tc></w:tr>{}</w:tbl>",
        row(cell("<w:gridSpan w:val=\"2\"/>", "wide") + &format!("<w:tc>{}</w:tc>", p("x"))),
        row(cell("", "one") + "<w:tc><w:p/></w:tc>" + &format!("<w:tc>{}</w:tc>", p("y"))),
        p("struck out"),
        row(format!("<w:tc>{inner}<w:p/></w:tc>")),
    );
    let (text, _) = told(&word(&body));
    assert_eq!(
        text,
        "| wide<br>b\\|c |  | x |\n| one<br>b\\|c |  | y |\n| \\| in \\| |"
    );
}

#[test]
fn changes_are_read_as_accepted_and_said() {
    let run = |text: &str| format!("<w:r><w:t>{text}</w:t></w:r>");
    let body = format!(
        "<w:p>{}<w:del><w:r><w:delText>old</w:delText></w:r></w:del><w:ins>{}</w:ins></w:p>\
         <w:p><w:pPr><w:rPr><w:del/></w:rPr></w:pPr>{}</w:p><w:p>{}</w:p>",
        run("pay "),
        run("new"),
        run("joined "),
        run("to this")
    );
    let (text, notes) = told(&word(&body));
    assert_eq!(text, "pay new\n\njoined to this");
    assert_eq!(
        notes,
        ["part 1: 2 tracked changes are not decided on: the text is as if all were accepted"]
    );
}

#[test]
fn notes_and_remarks_stand_below_what_they_are_about() {
    let body = "<w:p><w:r><w:t>Claim</w:t><w:footnoteReference w:id=\"7\"/></w:r>\
        <w:r><w:t> made</w:t><w:commentReference w:id=\"0\"/></w:r></w:p>";
    let note = format!(
        "<w:footnote w:id=\"0\" w:type=\"separator\"><w:p/></w:footnote>\
         <w:footnote w:id=\"7\">{}</w:footnote><w:footnote w:id=\"8\">{}</w:footnote>",
        p("source"),
        p("orphan")
    );
    let remark = format!(
        "<w:comment w:id=\"0\" w:author=\"Ann\">{}</w:comment>",
        p("sure?")
    );
    let file = word(body)
        .with(
            MAIN,
            "r1",
            "footnotes",
            "word/footnotes.xml",
            word_part("footnotes", &note),
        )
        .with(
            MAIN,
            "r2",
            "comments",
            "word/comments.xml",
            word_part("comments", &remark),
        );
    let (text, notes) = told(&file);
    assert_eq!(
        text,
        "Claim[note 1] made[comment 1]\n[note 1: source]\n[comment 1, Ann: sure?]\n\n\
         [note without a place: orphan]"
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn what_stands_above_and_below_the_pages_is_told_once() {
    let body = format!(
        "{}<w:p><w:pPr><w:sectPr><w:headerReference r:id=\"h\"/></w:sectPr></w:pPr></w:p>\
         <w:sectPr><w:headerReference r:id=\"h\"/><w:footerReference r:id=\"f\"/></w:sectPr>",
        p("body")
    );
    let shape =
        "<w:p><w:r><w:pict><v:shape><v:textpath string=\"DRAFT\"/></v:shape></w:pict></w:r></w:p>";
    let file = word(&body)
        .with(
            MAIN,
            "h",
            "header",
            "word/header1.xml",
            word_part("hdr", shape),
        )
        .with(
            MAIN,
            "f",
            "footer",
            "word/footer1.xml",
            word_part("ftr", &p("page foot")),
        );
    let (text, _) = told(&file);
    assert_eq!(
        text,
        "[above the pages] DRAFT\n\n[below the pages] page foot\n\nbody"
    );
}

#[test]
fn hidden_text_is_marked_and_links_name_their_address() {
    let body = "<w:p><w:r><w:t>Seen</w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t> not</w:t></w:r>\
        <w:r><w:rPr><w:rStyle w:val=\"Secret\"/></w:rPr><w:t> this</w:t></w:r></w:p>\
        <w:p><w:hyperlink r:id=\"l\"><w:r><w:t>terms</w:t></w:r></w:hyperlink><w:r><w:t> and </w:t></w:r>\
        <w:r><w:fldChar w:fldCharType=\"begin\"/><w:instrText> HYPERLINK \"https://b.example\" </w:instrText>\
        <w:fldChar w:fldCharType=\"separate\"/><w:t>more</w:t><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>";
    let (text, notes) = told(&styled(body).link(MAIN, "l", "https://a.example/t"));
    assert_eq!(
        text,
        "Seen[hidden:  not this]\n\nterms <https://a.example/t> and more <https://b.example>"
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn what_is_drawn_is_counted_and_its_words_are_kept() {
    let drawing = |inside: &str| format!("<w:p><w:r><w:drawing>{inside}</w:drawing></w:r></w:p>");
    let choice = format!(
        "<w:p><w:r><mc:AlternateContent><mc:Choice><w:drawing><w:txbxContent>{0}</w:txbxContent>\
         </w:drawing></mc:Choice><mc:Fallback><w:pict><w:txbxContent>{0}</w:txbxContent></w:pict>\
         </mc:Fallback></mc:AlternateContent></w:r></w:p>",
        p("boxed")
    );
    let body = [
        drawing("<wp:docPr id=\"1\" descr=\"a cat\"/><a:blip r:embed=\"i\"/>"),
        drawing("<wp:docPr id=\"2\"/><c:chart r:id=\"c\"/>"),
        drawing("<dgm:relIds r:dm=\"d\"/>"),
        choice,
        "<w:p><w:r><w:object><v:imagedata r:id=\"i2\"/><o:OLEObject r:id=\"e\"/></w:object></w:r></w:p>"
            .to_owned(),
        "<w:p><m:oMath><m:r><m:t>x=</m:t></m:r><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den>\
         <m:r><m:t>b</m:t></m:r></m:den></m:f></m:oMath></w:p>"
            .to_owned(),
    ]
    .concat();
    let diagram = "<dgm:dataModel xmlns:dgm=\"d\" xmlns:a=\"a\"><dgm:t><a:bodyPr/>\
        <a:p><a:r><a:t>Plan</a:t></a:r></a:p></dgm:t><dgm:t><a:p><a:r><a:t>Do</a:t></a:r></a:p></dgm:t>\
        </dgm:dataModel>";
    let mut file = word(&body)
        .with(MAIN, "c", "chart", "word/charts/chart1.xml", "<c/>")
        .with(MAIN, "d", "diagramData", "word/diagrams/data1.xml", diagram)
        .with(
            "word/charts/chart1.xml",
            "x",
            "package",
            "word/embeddings/b.xlsx",
            "x",
        )
        .part("word/media/i.png", "x")
        .part("word/media/i2.png", "x")
        .part("word/embeddings/o.bin", "x");
    file.related(MAIN, "i", "image", "word/media/i.png");
    file.related(MAIN, "i2", "image", "word/media/i2.png");
    file.related(MAIN, "e", "oleObject", "word/embeddings/o.bin");
    let (text, notes) = told(&file);
    assert_eq!(
        text,
        "[picture: a cat]\n\n[chart]\n\n[diagram] Plan; Do\n\n[text box] boxed\n\n[packed file]\n\n\
         x=(a)/(b)"
    );
    assert_eq!(
        notes,
        [
            "part 1: 1 picture was not read",
            "part 1: 1 chart was not read",
            "part 1: files packed inside were not read",
            "part 1: 1 equation is given as plain letters, without the layout",
        ]
    );
}

#[test]
fn letters_only_a_font_knows_are_marked_and_forms_are_read() {
    let body = "<w:p><w:r><w:sym w:font=\"Wingdings\" w:char=\"F0FC\"/><w:t> yes </w:t>\
        <w:sym w:font=\"Webdings\" w:char=\"F021\"/><w:t>\u{E123}</w:t></w:r></w:p>\
        <w:p><w:r><w:fldChar w:fldCharType=\"begin\"><w:ffData><w:checkBox><w:default w:val=\"0\"/>\
        <w:checked/></w:checkBox></w:ffData></w:fldChar></w:r><w:r><w:t> agreed</w:t></w:r></w:p>";
    let (text, notes) = told(&word(body));
    assert_eq!(text, "✓ yes \u{FFFD}\u{FFFD}\n\n[x] agreed");
    assert_eq!(notes, ["part 1: 2 letters could not be read"]);
}

#[test]
fn a_template_of_ready_made_pieces_is_read_for_them() {
    let pieces = format!(
        "<w:docParts><w:docPart>{}</w:docPart></w:docParts>",
        p("cover")
    );
    let file = word("<w:p/>").with(
        MAIN,
        "g",
        "glossaryDocument",
        "word/glossary/document.xml",
        word_part("glossaryDocument", &pieces),
    );
    let (text, _) = told(&file);
    assert!(
        text.starts_with("[the document is empty;") && text.ends_with("cover"),
        "{text}"
    );
}

#[test]
fn a_long_text_is_cut_between_paragraphs() {
    let body: String = (0..400)
        .map(|n| p(&format!("paragraph {n} {}", "word ".repeat(20))))
        .collect();
    let document = document(&word(&body));
    assert!(document.pages.len() > 5, "{}", document.pages.len());
    assert!(
        document
            .pages
            .iter()
            .all(|page| page.starts_with("paragraph ") && page.len() < 5_000)
    );
    let whole = document.pages.join("\n\n");
    assert!((0..400).all(|n| whole.contains(&format!("paragraph {n} "))));
}
