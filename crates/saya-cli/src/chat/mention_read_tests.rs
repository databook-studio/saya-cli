//! The reading of `@path` tokens in a sent message.

use super::{MAX_MENTIONS, mentioned};

/// A mention is a `@` that starts a word: an address inside a word is not a
/// path, and the same path named twice is carried once.
#[test]
fn a_mention_starts_a_word_and_is_carried_once() {
    let message = "compare @src/a.rs with @src/b.rs, not mail@saya.dev, and @src/a.rs again";
    assert_eq!(mentioned(message), vec!["src/a.rs", "src/b.rs"]);
    assert!(mentioned("no mentions here").is_empty());
    assert!(mentioned("a bare @ names nothing").is_empty());
}

/// One message carries a bounded number of files, whatever it names.
#[test]
fn the_mentions_a_message_carries_are_bounded() {
    let message: String = (0..MAX_MENTIONS + 4)
        .map(|index| format!("@src/f{index}.rs "))
        .collect();
    let named = mentioned(&message);
    assert_eq!(
        named.len(),
        MAX_MENTIONS,
        "the mention bound is the one this module states"
    );
    assert_eq!(named[0], "src/f0.rs", "the first ones are the ones kept");
}
