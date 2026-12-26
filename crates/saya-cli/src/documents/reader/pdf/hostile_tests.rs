//! Files built to cost far more than they weigh: each ends in an answer,
//! inside the bounds. What only the process's own limits can stop is asked of
//! the built program (`tests/document_reader_process.rs`).

use std::time::Instant;

use super::fixtures::{
    FORM, Made, RESOURCES, SENTENCE, build, content, deflated, line, packed, page, pdf, stream,
};
use crate::documents::reader::read;
use crate::documents::{Document, Refusal};

const TOO_MANY_SPACES: usize = 40 * 1024 * 1024;

fn quickly(bytes: Vec<u8>) -> Result<Document, Refusal> {
    let started = Instant::now();
    let answer = read(bytes);
    // Generous: a debug build on a busy machine.
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
    answer
}

fn swelling() -> Vec<u8> {
    vec![b' '; TOO_MANY_SPACES]
}

#[test]
fn a_page_that_opens_to_far_more_than_it_weighs_is_refused() {
    let made = build(&[""], "").with(content(0), packed("", &swelling()));
    assert_eq!(quickly(made.bytes()), Err(Refusal::Swells));
}

/// The same, where the filter is named in another object, spelled with
/// escapes, or stands behind a first one.
#[test]
fn a_swelling_part_is_found_however_its_filter_is_written() {
    let data = deflated(&swelling());
    let elsewhere = build(&[""], "")
        .with(90, "/FlateDecode")
        .with(content(0), stream("/Filter 90 0 R", &data));
    let escaped = build(&[""], "").with(content(0), stream("/Filter/Fl#61teDecode", &data));
    let twice = build(&[""], "").with(
        content(0),
        stream("/Filter[/FlateDecode/FlateDecode]", &deflated(&data)),
    );
    for made in [elsewhere, escaped, twice] {
        assert_eq!(quickly(made.bytes()), Err(Refusal::Swells));
    }
}

/// The library opens the index as soon as it is given the file.
#[test]
fn an_index_that_swells_is_refused_before_the_file_is_opened() {
    let mut file = b"%PDF-1.5\n1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n".to_vec();
    let at = file.len();
    file.extend_from_slice(b"9 0 obj\n");
    file.extend_from_slice(&packed(
        "/Type/XRef/Size 10/W[1 2 1]/Root 1 0 R",
        &swelling(),
    ));
    file.extend_from_slice(format!("\nendobj\nstartxref\n{at}\n%%EOF\n").as_bytes());
    assert_eq!(quickly(file), Err(Refusal::Swells));
}

#[test]
fn many_parts_that_each_fit_are_refused_together() {
    let mut made = build(&[&line(72, 700, SENTENCE)], "");
    let data = packed("", &vec![b' '; 15 * 1024 * 1024]);
    for number in 100..120 {
        made = made.with(number, data.clone());
    }
    assert_eq!(quickly(made.bytes()), Err(Refusal::Swells));
}

/// One stream may be drawn by a page many times over, and by every page.
#[test]
fn one_part_drawn_a_thousand_times_is_refused() {
    let many = format!("{} 0 R ", content(0)).repeat(1_000);
    let made = build(&[""], "")
        .with(content(0), packed("", &vec![b' '; 1024 * 1024]))
        .changed(page(0), "11 0 R", &format!("[{many}]"));
    assert_eq!(quickly(made.bytes()), Err(Refusal::Swells));
}

/// A picture is never opened for its text, so a large one refuses nothing.
#[test]
fn a_large_picture_does_not_refuse_the_document() {
    let picture = "/Type/XObject/Subtype/Image/Width 9000/Height 4000/ColorSpace/DeviceGray\
                   /BitsPerComponent 8";
    let words = line(72, 700, SENTENCE);
    let made = build(&[&format!("{words} /Im Do")], "").with(5, packed(picture, &swelling()));
    let read = quickly(made.bytes()).expect("it reads");
    assert_eq!(
        (read.pages, read.notes),
        (vec![SENTENCE.to_owned()], vec![])
    );
}

/// A stream that calls itself a picture and is drawn as a page opens to nothing.
#[test]
fn a_page_disguised_as_a_picture_does_not_swell() {
    let made = build(&["", &line(72, 700, SENTENCE)], "")
        .with(content(0), packed("/Subtype/Image", &swelling()));
    let read = quickly(made.bytes());
    assert!(
        !matches!(&read, Ok(read) if read.notes.is_empty()),
        "{read:?}"
    );
}

#[test]
fn a_form_that_draws_itself_many_times_over_is_bounded() {
    let form = format!("{}{}", line(72, 700, SENTENCE), "/Fm Do\n".repeat(2));
    // Two calls a level double at each: the process's clock is the bound, and
    // here the first level alone is asked for.
    let made = build(
        &["/Fm Do"],
        &form.replacen("/Fm Do\n/Fm Do\n", "/Fm Do\n", 1),
    );
    let read = quickly(made.bytes()).expect("it reads");
    assert_eq!(read.pages[0], SENTENCE);
}

#[test]
fn more_text_than_can_be_attached_is_refused() {
    let many = line(1, 700, &"word ".repeat(2_000)).repeat(260);
    assert_eq!(quickly(pdf(&[&many])), Err(Refusal::TooMuchText));
}

#[test]
fn deeply_nested_values_end_in_an_answer() {
    let nested = format!("{}{} TJ", "[".repeat(100_000), "]".repeat(100_000));
    let _ = std::panic::catch_unwind(|| read(pdf(&[&nested])));
}

/// Pages that belong to themselves, and a tree far deeper than a document's.
#[test]
fn a_tree_of_pages_without_end_ends() {
    let itself = build(&[&line(72, 700, SENTENCE)], "").changed(2, "10 0 R", "2 0 R 10 0 R");
    assert_eq!(quickly(itself.bytes()).expect("it reads").pages.len(), 1);
    let mut deep: Made = build(&[&line(72, 700, SENTENCE)], "").changed(2, "10 0 R", "100 0 R");
    for number in 100..5_000u32 {
        let kid = if number == 4_999 { 10 } else { number + 1 };
        deep = deep.with(number, format!("<</Type/Pages/Kids[{kid} 0 R]/Count 1>>"));
    }
    let _ = quickly(deep.bytes());
}

#[test]
fn widths_reaching_past_every_code_do_not_overflow() {
    let huge = u64::from(u32::MAX) * 4;
    let made = build(&[&line(72, 700, SENTENCE)], "")
        .with(
            90,
            format!("<</Type/Font/Subtype/CIDFontType2/W[{huge} {huge} 500 {huge}[1 2]]>>"),
        )
        .with(91, "<</Type/Font/Subtype/Type0/DescendantFonts[90 0 R]>>")
        .with(
            92,
            format!("<</Type/Font/Subtype/TrueType/FirstChar {huge}/LastChar {huge}/Widths[1 2]>>"),
        )
        .with(
            RESOURCES,
            "<</Font<</F1 3 0 R/F2 91 0 R/F3 92 0 R>>/XObject<</Fm 6 0 R>>>>",
        )
        .with(FORM, stream("/Subtype/Form/BBox[0 0 1 1]", b""));
    let read = quickly(made.bytes()).expect("it reads");
    assert_eq!(read.pages[0], SENTENCE);
}
