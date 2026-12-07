//! Path detection: the shapes a terminal inserts for a dropped or pasted file.

use super::{MAX_CANDIDATES, candidates, is_image_name};

fn found(message: &str) -> Vec<String> {
    candidates(message)
}

#[test]
fn an_at_mention_names_an_image() {
    assert_eq!(found("what is in @shots/a.png?"), ["shots/a.png"]);
}

#[test]
fn quoted_paths_keep_their_spaces() {
    assert_eq!(
        found("see '/tmp/My Shots/a b.PNG' now"),
        ["/tmp/My Shots/a b.PNG"]
    );
    assert_eq!(found("see \"/tmp/x y.jpg\""), ["/tmp/x y.jpg"]);
}

#[test]
fn escaped_spaces_are_one_path() {
    assert_eq!(
        found("look /Users/me/Screen\\ Shot\\ 1.png please"),
        ["/Users/me/Screen Shot 1.png"]
    );
}

#[test]
fn a_file_url_is_decoded_to_a_path() {
    assert_eq!(found("file:///tmp/a%20b.webp"), ["/tmp/a b.webp"]);
}

#[test]
fn only_png_jpg_jpeg_gif_webp_count() {
    assert_eq!(
        found("a.png b.jpg c.jpeg d.gif e.webp f.txt g.svg h.bmp notes.png.txt"),
        ["a.png", "b.jpg", "c.jpeg", "d.gif", "e.webp"]
    );
    assert!(is_image_name("X.JPEG"));
    assert!(!is_image_name("x.rs"));
}

#[test]
fn trailing_punctuation_and_repeats_are_dropped() {
    assert_eq!(found("a.png, then a.png; and (b.gif)."), ["a.png", "b.gif"]);
}

#[test]
fn text_with_no_image_finds_nothing() {
    assert!(found("explain @src/main.rs and the png format").is_empty());
}

#[test]
fn the_scan_is_bounded() {
    let message = (0..40)
        .map(|n| format!("i{n}.png"))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(found(&message).len(), MAX_CANDIDATES);
}
