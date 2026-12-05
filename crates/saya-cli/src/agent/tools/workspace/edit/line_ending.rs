//! Line-ending translation for the `edit` replace variant. A file checked out
//! with CRLF endings cannot be matched by an anchor whose lines end in bare
//! newlines, which is how a model states a multi-line anchor. When the anchor
//! matches nowhere as written and its CRLF spelling matches, the edit uses
//! that spelling for the anchor and the replacement. A byte-exact match
//! always wins, and nothing else is normalized.

use std::borrow::Cow;

use super::anchor::find_matches;

/// Spells every bare `\n` as `\r\n`; a `\r\n` already present stays as it is.
fn to_crlf(text: &str) -> String {
    let mut spelled = String::with_capacity(text.len() + 8);
    let mut previous = '\0';
    for character in text.chars() {
        if character == '\n' && previous != '\r' {
            spelled.push('\r');
        }
        spelled.push(character);
        previous = character;
    }
    spelled
}

/// The anchor and replacement the edit applies: as written when the anchor
/// matches the file that way, in CRLF spelling when only that spelling does.
pub(super) fn resolve<'a>(
    current: &str,
    old_text: &'a str,
    new_text: &'a str,
) -> (Cow<'a, str>, Cow<'a, str>) {
    let as_written = (Cow::Borrowed(old_text), Cow::Borrowed(new_text));
    if !old_text.contains('\n') || !current.contains("\r\n") {
        return as_written;
    }
    if !find_matches(current, old_text).is_empty() {
        return as_written;
    }
    let anchor = to_crlf(old_text);
    if anchor == old_text || find_matches(current, &anchor).is_empty() {
        return as_written;
    }
    (Cow::Owned(anchor), Cow::Owned(to_crlf(new_text)))
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn crlf_spelling_is_used_only_when_it_is_the_one_that_matches() {
        let (old, new) = resolve("a\r\nb\r\n", "a\nb", "x\ny");
        assert_eq!((old.as_ref(), new.as_ref()), ("a\r\nb", "x\r\ny"));
        let (old, _) = resolve("a\nb\r\n", "a\nb", "x");
        assert_eq!(old.as_ref(), "a\nb", "an as-written match wins");
        let (old, _) = resolve("a\nb\n", "a\nb", "x");
        assert_eq!(old.as_ref(), "a\nb", "an LF file is untouched");
        let (old, _) = resolve("a\r\nc\r\n", "a\nb", "x");
        assert_eq!(old.as_ref(), "a\nb", "no match either way stays as written");
        let (_, new) = resolve("a\r\nb\r\n", "a\nb", "x\r\ny\nz");
        assert_eq!(new.as_ref(), "x\r\ny\r\nz", "no doubled carriage returns");
    }
}
