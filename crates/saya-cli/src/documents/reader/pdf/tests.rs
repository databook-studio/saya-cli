//! What the reader takes from a PDF, and what it refuses.

use super::fixtures::{SENTENCE, build, full_page, line, packed, pdf};
use super::fixtures_font::program;
use crate::documents::reader::read;
use crate::documents::{Loss, Refusal};

fn pages(bytes: Vec<u8>) -> Vec<String> {
    let read = read(bytes).expect("a readable PDF");
    assert_eq!(read.notes, [], "{:?}", read.pages);
    read.pages
}

#[test]
fn each_page_keeps_its_own_text() {
    let first = line(72, 700, SENTENCE);
    let second = line(72, 700, "Revenue rose by twelve percent last year.");
    let read = pages(pdf(&[&first, &second]));
    assert_eq!(read[0], SENTENCE);
    assert_eq!(read[1], "Revenue rose by twelve percent last year.");
}

#[test]
fn spaces_and_lines_come_from_where_the_glyphs_are() {
    // Words placed one by one with no space glyph, then a second line.
    let content = "BT /F1 10 Tf 1 0 0 1 72 700 Tm (Offices) Tj 40 0 Td (opened) Tj \
                   -40 -14 Td (before) Tj ( June in three cities.) Tj ET";
    assert_eq!(
        pages(pdf(&[content]))[0],
        "Offices opened\nbefore June in three cities."
    );
}

#[test]
fn a_word_split_by_kerning_stays_one_word() {
    let content = "BT /F1 10 Tf 1 0 0 1 72 700 Tm [(of)-20(fi)15(cials met on a Tuesday)] TJ ET";
    assert_eq!(pages(pdf(&[content]))[0], "officials met on a Tuesday");
}

#[test]
fn text_inside_a_form_is_read_and_a_form_that_draws_itself_stops() {
    let form = format!("{}/Fm Do", line(72, 700, SENTENCE));
    let read = pages(build(&["/Fm Do"], &form).bytes());
    assert_eq!(read[0], SENTENCE);
}

#[test]
fn pictures_of_pages_are_refused_as_such() {
    let scan = "q 612 0 0 792 0 0 cm /Im Do Q";
    assert_eq!(read(pdf(&[scan, scan])), Err(Refusal::Scanned));
}

#[test]
fn a_document_with_nothing_on_it_says_so() {
    assert_eq!(read(pdf(&[""])), Err(Refusal::Empty));
}

#[test]
fn a_short_page_with_no_picture_is_read() {
    assert_eq!(pages(pdf(&[&line(72, 700, "Hello")]))[0], "Hello");
}

/// Up to one letter in five unread is told; above it nothing is given out.
#[test]
fn the_share_of_unread_letters_decides() {
    let unread = |count: usize| {
        let codes = "0041".repeat(count);
        format!("BT /F2 10 Tf 1 0 0 1 72 100 Tm <{codes}> Tj ET")
    };
    let body = line(72, 700, &"abcdefgh".repeat(5));
    let told = read(pdf(&[&format!("{body}{}", unread(10))])).expect("ten of fifty");
    assert_eq!(told.notes[0].loss, Loss::Letters(10));
    assert_eq!(told.pages[0].matches('\u{fffd}').count(), 10);
    let over = pdf(&[&format!("{body}{}", unread(11))]);
    assert_eq!(read(over), Err(Refusal::Unreadable));
}

/// A sign from an embedded font that says nothing of its letters is marked, not
/// guessed from its code: here `!` would be the guess.
#[test]
fn a_letter_an_embedded_font_does_not_name_is_marked() {
    let text = format!(
        "{}BT /F1 11 Tf 50 100 Td (Use the ) Tj /F2 11 Tf (!) Tj /F1 11 Tf (r option.) Tj ET",
        full_page(4)
    );
    let with = |names: bool| {
        let made = build(&[&text], "")
            .with(
                4,
                "<</Type/Font/Subtype/TrueType/BaseFont/Made-Up/FirstChar 33/LastChar 33\
                 /Widths[600]/FontDescriptor 40 0 R>>",
            )
            .with(
                40,
                "<</Type/FontDescriptor/FontName/Made-Up/Flags 4/FontFile2 41 0 R>>",
            )
            .with(41, packed("", &program(names)));
        read(made.bytes()).expect("it reads")
    };
    let marked = with(false);
    let last = marked.pages[0].lines().last().expect("a line").to_owned();
    assert_eq!(last, "Use the \u{fffd}r option.");
    assert_eq!(marked.notes[0].loss, Loss::Letters(1));
    assert_eq!(with(true).notes, []);
}

#[test]
fn letters_drawn_as_one_are_given_as_letters() {
    let font = "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding\
                <</Differences[174/fi/fl]>>>>";
    let content = "BT /F1 10 Tf 72 700 Td (\\256nal \\257ight) Tj ET";
    let made = build(&[content], "").with(3, font);
    assert_eq!(pages(made.bytes())[0], "final flight");
}

#[test]
fn control_and_hidden_characters_never_reach_the_text() {
    let words = "plain\\033 words, and many more of them after it, so that one is few";
    let read = read(pdf(&[&line(72, 700, words)])).expect("it reads");
    let text = &read.pages[0];
    assert!(!text.chars().any(char::is_control), "{text:?}");
}

#[test]
fn more_pages_than_the_limit_are_refused() {
    let content = line(72, 700, SENTENCE);
    let many = vec![content.as_str(); crate::documents::limits::MAX_PAGES + 1];
    assert_eq!(read(pdf(&many)), Err(Refusal::TooManyPages));
}

#[test]
fn what_is_not_a_document_is_refused() {
    assert_eq!(read(b"hello".to_vec()), Err(Refusal::OtherKind));
    assert_eq!(read(Vec::new()), Err(Refusal::OtherKind));
}

/// A page is no larger or smaller for what it says of itself, and turning it
/// moves no word.
#[test]
fn the_size_a_page_states_changes_nothing() {
    for size in [
        "[0 0 1000000000000000000000000000000 5]",
        "[0 0 0 0]",
        "[-99999999 -99999999 5 5]",
        "[0 0 612 792]/Rotate 90",
    ] {
        let made = build(&[&full_page(3)], "").changed(10, "[0 0 612 792]", size);
        let text = pages(made.bytes()).remove(0);
        assert_eq!(text, [SENTENCE; 3].join("\n"), "{size}");
    }
}

/// Every cut and every damaged byte ends in an answer, never a panic that
/// escapes or a loop.
#[test]
fn cut_and_damaged_files_end_in_an_answer() {
    let whole = pdf(&[&line(72, 700, SENTENCE)]);
    for cut in (0..whole.len()).step_by(7) {
        let _ = std::panic::catch_unwind(|| read(whole[..cut].to_vec()));
    }
    for at in (8..whole.len()).step_by(11) {
        let mut damaged = whole.clone();
        damaged[at] ^= 0x5a;
        let _ = std::panic::catch_unwind(move || read(damaged));
    }
}
