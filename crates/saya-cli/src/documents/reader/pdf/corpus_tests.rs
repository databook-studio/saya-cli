//! Small documents written byte by byte, each with the text it holds.

use super::fixtures::SENTENCE;
use crate::documents::reader::read;
use crate::documents::{Document, Loss, Note, Refusal};

macro_rules! sample {
    ($name:literal) => {
        (
            $name,
            &include_bytes!(concat!("corpus/", $name, ".pdf"))[..],
            include_str!(concat!("corpus/", $name, ".txt")),
        )
    };
}

fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

fn document(name: &str, bytes: &[u8]) -> Document {
    read(bytes.to_vec()).unwrap_or_else(|why| panic!("{name}: {why}"))
}

/// Every word in order, and nothing said to be lost; of right-to-left text,
/// that its order is not sure.
#[test]
fn every_word_is_read_in_order() {
    for (name, bytes, truth) in [
        sample!("h01-plain"),
        sample!("h02-positioned-words"),
        sample!("h03-columns-interleaved"),
        sample!("h04-table"),
        sample!("h05-rotated"),
        sample!("h06-form-fields"),
        sample!("h07-object-streams"),
        sample!("h08-encodings"),
        sample!("h09-header-footer"),
        sample!("h10-latex-like"),
        sample!("h11-glyph-per-command"),
        sample!("h12-words-by-position"),
        sample!("h13-form-xobject"),
        sample!("r2-unicode-cmap"),
        sample!("r3-builtin-encoding"),
        sample!("r4-unknown-glyph-name"),
        sample!("r5-right-to-left"),
        sample!("r6-vowel-sign-order"),
        sample!("r7-narrow-word-gap"),
    ] {
        let read = document(name, bytes);
        assert_eq!(words(&read.pages.join("\n")), words(truth), "{name}");
        let of_order = |note: &Note| note.loss == Loss::RightToLeft;
        let turned = name == "r5-right-to-left";
        assert_eq!(read.notes.iter().any(of_order), turned, "{name}");
        assert_eq!(read.notes.len(), usize::from(turned), "{name}");
    }
}

#[test]
fn a_document_with_no_letters_to_read_is_refused() {
    let (_, unmapped, _) = sample!("x01-no-tounicode");
    assert_eq!(read(unmapped.to_vec()), Err(Refusal::Unreadable));
}

#[test]
fn a_cut_file_is_refused_or_told() {
    let (_, cut, _) = sample!("x02-truncated");
    match read(cut.to_vec()) {
        Err(why) => assert!(matches!(why, Refusal::Broken | Refusal::Empty), "{why}"),
        Ok(read) => assert!(!read.notes.is_empty(), "{read:?}"),
    }
}

#[test]
fn a_document_locked_with_a_password_is_refused() {
    let bytes = include_bytes!("corpus/l1-password.pdf");
    assert_eq!(read(bytes.to_vec()), Err(Refusal::Password));
}

#[test]
fn a_document_that_only_restricts_its_reader_is_read() {
    let read = document("l2", include_bytes!("corpus/l2-owner-only.pdf"));
    assert_eq!(read.pages, [SENTENCE]);
    assert_eq!(read.notes, []);
}

#[test]
fn a_form_that_draws_itself_ends() {
    let (_, bytes, _) = sample!("x07-form-recursion");
    let started = std::time::Instant::now();
    let answer = read(bytes.to_vec());
    assert!(started.elapsed().as_secs() < 10, "{answer:?}");
    assert!(answer.is_ok_and(|read| read.pages[0].len() < 8192));
}
