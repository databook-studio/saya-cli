//! PowerPoint files.

use super::{deck, shape, slide, told};

const MAIN: &str = "ppt/presentation.xml";
const FIRST: &str = "ppt/slides/slide1.xml";

#[test]
fn a_slide_is_its_title_its_points_and_what_was_typed_below_it() {
    let points = "<p:sp><p:nvPr><p:ph idx=\"1\"/></p:nvPr><p:txBody>\
        <a:p><a:r><a:t>one</a:t></a:r></a:p><a:p><a:pPr lvl=\"1\"/><a:r><a:t>inner</a:t></a:r></a:p>\
        <a:p><a:pPr><a:buNone/></a:pPr><a:r><a:t>plain</a:t></a:r></a:p>\
        <a:p><a:pPr><a:buAutoNum type=\"arabicPeriod\"/></a:pPr><a:r><a:t>first</a:t></a:r></a:p>\
        <a:p><a:pPr><a:buAutoNum type=\"arabicPeriod\"/></a:pPr><a:r><a:t>second</a:t></a:r></a:p>\
        </p:txBody></p:sp>";
    let notes = slide(
        &(shape("body", &["say this"]) + &shape("sldNum", &["1"])),
        "",
    );
    let file = deck(&[
        &(shape("title", &["Plan"]) + points),
        &shape("", &["Second"]),
    ])
    .with(FIRST, "n", "notesSlide", "ppt/notesSlides/n1.xml", notes);
    let (text, told) = told(&file);
    assert_eq!(
        text,
        "# Plan\n- one\n  - inner\nplain\n1. first\n2. second\nNotes:\nsay this\n---\nSecond"
    );
    assert!(told.is_empty(), "{told:?}");
}

#[test]
fn slides_are_in_the_order_they_are_shown_and_a_hidden_one_is_marked() {
    let main = "<p:presentation xmlns:p=\"p\" xmlns:r=\"r\"><p:sldIdLst><p:sldId id=\"256\" r:id=\"b\"/>\
        <p:sldId id=\"257\" r:id=\"a\"/><p:sldId id=\"258\" r:id=\"gone\"/></p:sldIdLst></p:presentation>";
    let mut file = super::File::new(MAIN, "application/x.presentationml.presentation.main+xml")
        .part(MAIN, main);
    for (id, name, text, stated) in [
        ("a", "ppt/slides/slide1.xml", "later", ""),
        ("b", "ppt/slides/slide2.xml", "sooner", "show=\"0\""),
    ] {
        file = file.with(MAIN, id, "slide", name, slide(&shape("", &[text]), stated));
    }
    let (text, notes) = told(&file);
    assert_eq!(text, "[this slide is hidden]\nsooner\n---\nlater\n---\n");
    assert_eq!(
        notes,
        ["slide 3: a part is damaged: some text may be missing"]
    );
}

#[test]
fn tables_pictures_charts_and_films_on_a_slide() {
    let cell = |text: &str| {
        format!("<a:tc><a:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></a:txBody></a:tc>")
    };
    let body = format!(
        "<p:graphicFrame><a:tbl><a:tr>{}{}</a:tr><a:tr>{}<a:tc hMerge=\"1\"><a:txBody><a:p/></a:txBody></a:tc></a:tr></a:tbl></p:graphicFrame>\
         <p:pic><p:cNvPr id=\"4\" descr=\"our office\"/><a:blip r:embed=\"i\"/></p:pic>\
         <p:pic><p:nvPr><a:videoFile r:link=\"v\"/></p:nvPr><a:blip r:embed=\"i\"/></p:pic>\
         <p:graphicFrame><c:chart r:id=\"c\"/></p:graphicFrame>\
         <mc:AlternateContent><mc:Choice><p:oleObj r:id=\"o\"/></mc:Choice><mc:Fallback>\
         <p:oleObj r:id=\"o\"><p:pic><a:blip r:embed=\"i2\"/></p:pic></p:oleObj></mc:Fallback></mc:AlternateContent>",
        cell("Year"),
        cell("Sum"),
        cell("2026")
    );
    let mut file = deck(&[&body])
        .with(FIRST, "c", "chart", "ppt/charts/chart1.xml", "<c/>")
        .part("ppt/media/i.png", "x")
        .part("ppt/media/i2.png", "x")
        .part("ppt/media/v.mp4", "x")
        .typed_as("ppt/media/v.mp4", "video/mp4")
        .part("ppt/embeddings/o.bin", "x");
    for (id, kind, to) in [
        ("i", "image", "ppt/media/i.png"),
        ("i2", "image", "ppt/media/i2.png"),
        ("v", "video", "ppt/media/v.mp4"),
        ("o", "oleObject", "ppt/embeddings/o.bin"),
    ] {
        file.related(FIRST, id, kind, to);
    }
    let (text, notes) = told(&file);
    assert_eq!(
        text,
        "| Year | Sum |\n| 2026 |  |\n[picture: our office]\n[sound or film]\n[picture]\n[chart]\n[packed file]"
    );
    assert_eq!(
        notes,
        [
            "slide 1: 2 pictures were not read",
            "slide 1: 1 sound or film was not read",
            "slide 1: 1 chart was not read",
            "slide 1: files packed inside were not read",
        ]
    );
}

#[test]
fn words_of_the_background_are_told_once_and_remarks_with_their_author() {
    let layout = slide(
        &(shape("title", &["Click to add"]) + &shape("", &["Confidential"])),
        "",
    );
    let master = slide(&shape("", &["ACME"]), "");
    let remarks =
        "<p:cmLst xmlns:p=\"p\"><p:cm authorId=\"3\"><p:text>too long</p:text></p:cm></p:cmLst>";
    let newer = "<p188:cmLst xmlns:p188=\"m\" xmlns:a=\"a\"><p188:cm authorId=\"{9}\"><p188:replyLst><p188:reply authorId=\"3\">\
        <p188:txBody><a:p><a:r><a:t>done</a:t></a:r></a:p></p188:txBody></p188:reply></p188:replyLst>\
        <p188:txBody><a:p><a:r><a:t>shorten</a:t></a:r></a:p></p188:txBody></p188:cm></p188:cmLst>";
    let mut file = deck(&[&shape("", &["one"]), &shape("", &["two"])])
        .with(FIRST, "l", "slideLayout", "ppt/slideLayouts/l1.xml", layout)
        .with(
            "ppt/slideLayouts/l1.xml",
            "m",
            "slideMaster",
            "ppt/slideMasters/m1.xml",
            master,
        )
        .with(FIRST, "k", "comments", "ppt/comments/c1.xml", remarks)
        .with(FIRST, "k2", "comments", "ppt/comments/c2.xml", newer)
        .with(
            MAIN,
            "au",
            "commentAuthors",
            "ppt/commentAuthors.xml",
            "<a xmlns:p=\"p\"><p:cmAuthor id=\"3\" name=\"Bo\"/></a>",
        );
    file.related(
        "ppt/slides/slide2.xml",
        "l",
        "slideLayout",
        "ppt/slideLayouts/l1.xml",
    );
    let (text, _) = told(&file);
    assert_eq!(
        text,
        "one\n[on the background of this slide and others like it] Confidential\n\
         [on the background of this slide and others like it] ACME\n[comment, Bo: too long]\n\
         [comment: shorten]\n[answer, Bo: done]\n---\ntwo"
    );
}
