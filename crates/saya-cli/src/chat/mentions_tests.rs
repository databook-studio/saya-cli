//! The reading of `@path` mentions: what the composer is offering while a
//! mention is typed, and how a pick is written.

use super::{accepted, pattern_for, query};

/// The list is open exactly while the composer's end is a mention being typed.
#[test]
fn the_popup_is_open_while_a_mention_is_typed_at_the_end() {
    assert_eq!(query("@"), Some(""));
    assert_eq!(query("look at @src/ma"), Some("src/ma"));
    // A space ends the mention: the path is named, the list is closed.
    assert_eq!(query("look at @src/ma.rs and more"), None);
    // A mention starts a word.
    assert_eq!(query("write to mail@example.com"), None);
    assert_eq!(query(""), None);
}

/// Accepting a row replaces the token being typed, and starts the next word.
#[test]
fn accepting_a_row_replaces_the_typed_token() {
    assert_eq!(
        accepted("look at @src/ma", "src/main.rs"),
        "look at @src/main.rs "
    );
    assert_eq!(accepted("@sr", "src/lib.rs"), "@src/lib.rs ");
    // Nothing is being typed: the line is left exactly as it was.
    assert_eq!(
        accepted("look at @src/a.rs now", "src/b.rs"),
        "look at @src/a.rs now"
    );
}

/// A walk narrowed to what was typed names a path prefix or part of a file name.
#[test]
fn a_narrowed_walk_names_the_fragment() {
    assert_eq!(pattern_for(""), "**/*");
    assert_eq!(pattern_for("main"), "**/*main*");
    assert_eq!(pattern_for("src/ma"), "**/src/ma*");
}
