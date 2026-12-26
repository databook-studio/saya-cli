//! What is missing or spoiled is said: a file whose text cannot be given whole
//! is refused, or carries a note.

use super::fixtures::{
    Made, RESOURCES, build, content, deflated, full_page, line, packed, page, stream,
};
use crate::documents::reader::read;
use crate::documents::{Loss, Note};

fn notes(made: &Made) -> Vec<Note> {
    read(made.bytes()).expect("some of it reads").notes
}

fn on(page: usize, loss: Loss) -> Note {
    Note {
        page: Some(page),
        loss,
    }
}

const WHOLE: Note = Note {
    page: None,
    loss: Loss::Damaged,
};

/// Two full pages, both compressed.
fn two_pages() -> Made {
    let text = full_page(20);
    build(&["", ""], "")
        .with(content(0), packed("", text.as_bytes()))
        .with(content(1), packed("", text.as_bytes()))
}

#[test]
fn a_whole_file_has_nothing_to_say() {
    assert_eq!(notes(&two_pages()), []);
}

#[test]
fn a_page_whose_text_is_spoiled_or_cut_is_named() {
    let whole = deflated(full_page(20).as_bytes());
    let mut spoiled = whole.clone();
    let middle = spoiled.len() / 2;
    spoiled[middle] ^= 0x5a;
    for data in [&spoiled[..], &whole[..whole.len() / 2]] {
        let made = two_pages().with(content(1), stream("/Filter/FlateDecode", data));
        let told = notes(&made);
        assert!(told.contains(&on(2, Loss::Damaged)), "{told:?}");
    }
}

#[test]
fn a_page_whose_text_is_gone_is_named() {
    let told = notes(&two_pages().without(content(1)));
    assert!(told.contains(&on(2, Loss::Damaged)), "{told:?}");
}

#[test]
fn a_page_that_is_gone_is_told() {
    assert!(notes(&two_pages().without(page(1))).contains(&WHOLE));
}

#[test]
fn a_font_that_is_gone_is_told() {
    let made = build(&[&full_page(3), &line(72, 700, "BT")], "").without(4);
    assert!(!notes(&made).is_empty());
}

/// An object whose start is spoiled is still listed by the file's table.
#[test]
fn an_object_the_index_lists_and_nobody_finds_is_told() {
    let made = two_pages().with(60, "<</Producer(x)>>");
    assert_eq!(notes(&made), []);
    let mut bytes = made.bytes();
    let at = super::streams::find(&bytes, b"\n60 0 obj", 0).expect("it is there");
    bytes[at + 1] = b'z';
    let read = read(bytes).expect("it reads");
    assert_eq!(read.notes, [WHOLE]);
}

#[test]
fn a_file_that_ends_early_is_told() {
    let bytes = two_pages().bytes();
    let end = super::streams::rfind(&bytes, b"startxref").expect("an end");
    let read = read(bytes[..end].to_vec()).expect("it is repaired");
    assert!(read.notes.contains(&WHOLE), "{:?}", read.notes);
}

/// Commands without a checksum still give some damage away.
#[test]
fn a_spoiled_command_is_told() {
    let text = full_page(4);
    for spoiled in [
        text.replacen(" Tj", " Tx", 1),
        text.replacen("/F1", "/G1", 1),
        text.replacen("ET\n", "ET\n(a) m\n", 1),
        // A string that is not closed takes the rest with it.
        text.replacen(") Tj", " Tj", 1),
        text.replacen("ET\n", "ET\n<zz\n", 1),
    ] {
        let told = notes(&build(&[&spoiled, &text], ""));
        assert!(told.contains(&on(1, Loss::Damaged)), "{told:?} {spoiled}");
    }
}

#[test]
fn a_spoiled_form_is_told() {
    let form = full_page(4).replacen(") Tj", " Tj", 1);
    assert_eq!(notes(&build(&["/Fm Do", &full_page(4)], &form)), [WHOLE]);
}

#[test]
fn a_picture_among_pages_of_text_is_named() {
    let text = full_page(20);
    let told = notes(&build(&[&text, "q 612 0 0 792 0 0 cm /Im Do Q"], ""));
    assert_eq!(told, [on(2, Loss::Picture)]);
}

/// A field of page 1, with `rest` in its dictionary.
fn with_field(rest: &str) -> Made {
    build(&[&line(72, 700, "Name of the person who asks:")], "")
        .changed(page(0), "/Resources", "/Annots[80 0 R]/Resources")
        .with(
            80,
            format!("<</Type/Annot/Subtype/Widget/Rect[300 695 400 712]{rest}>>"),
        )
}

#[test]
fn a_field_the_file_does_not_draw_is_read_in_its_place() {
    for value in ["/FT/Tx/V(Robin Example)", "/FT/Ch/V[(Robin)(Example)]"] {
        let read = read(with_field(value).bytes()).expect("it reads");
        assert!(
            read.pages[0].starts_with("Name of the person who asks: Robin"),
            "{:?}",
            read.pages
        );
        assert_eq!(read.notes, []);
    }
}

#[test]
fn a_field_that_was_removed_is_told() {
    let made = with_field("").without(80);
    assert_eq!(notes(&made), [on(1, Loss::FieldsGone(1))]);
}

#[test]
fn a_field_whose_value_cannot_be_read_is_told() {
    let made = with_field("/FT/Tx/V 81 0 R").with(81, stream("", b"long"));
    assert_eq!(notes(&made), [on(1, Loss::Fields(1))]);
}

#[test]
fn an_empty_or_hidden_field_is_no_loss() {
    for rest in [
        "/FT/Tx/V()",
        "/FT/Tx",
        "/FT/Btn/V/Off",
        "/FT/Tx/F 2/V(secret)",
    ] {
        assert_eq!(notes(&with_field(rest)), [], "{rest}");
    }
}

#[test]
fn files_packed_inside_and_a_form_of_another_format_are_told() {
    let packed_files = build(&[&full_page(2)], "").changed(
        1,
        "/Pages",
        "/Names<</EmbeddedFiles<</Names[]>>>>/Pages",
    );
    assert_eq!(notes(&packed_files)[0].loss, Loss::PackedFiles);
    let other = build(&[&full_page(2)], "").changed(
        1,
        "/Pages",
        "/NeedsRendering true/AcroForm<</XFA()>>/Pages",
    );
    assert_eq!(notes(&other)[0].loss, Loss::OtherForm);
}

/// The fonts of a page are asked for by the page that uses them.
#[test]
fn a_set_of_fonts_that_is_gone_names_the_page() {
    let told = notes(&two_pages().with(
        RESOURCES,
        "<</Font<</F1 3 0 R/F9 99 0 R>>/XObject<</Im 5 0 R/Fm 6 0 R>>>>",
    ));
    assert!(told.contains(&on(1, Loss::Damaged)), "{told:?}");
}
