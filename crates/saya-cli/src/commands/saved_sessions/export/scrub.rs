//! The one scrub every exported string goes through: the shared redactor
//! (secret markers, credential headers, env assignments, URLs with
//! credentials, private keys), then key-shaped tokens and bearer values the
//! redactor's `key=value` shapes do not name, then the home directory.
//!
//! Total over any `&str`: no indexing past a char boundary, no panic, and an
//! unterminated shape redacts to its end rather than passing through.

use saya_store::redact;

const REDACTED: &str = "[redacted]";

/// Prefixes of well-known key formats. A word starting with one and carrying
/// at least [`MIN_TAIL`] more key characters is a key.
const KEY_PREFIXES: [&str; 9] = [
    "sk-",
    "ghp_",
    "gho_",
    "ghs_",
    "github_pat_",
    "xoxb-",
    "xoxp-",
    "AKIA",
    "AIza",
];
const MIN_TAIL: usize = 12;

pub(crate) fn scrub(value: &str, home: Option<&str>) -> String {
    let redacted = redact(value);
    let tokens = redact_tokens(&redacted);
    without_home(&tokens, home)
}

fn is_key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '+' | '=' | '~')
}

/// Replaces every key-shaped word and every value following `Bearer `.
fn redact_tokens(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while !rest.is_empty() {
        if let Some(after) = strip_bearer(rest) {
            let end = after.find(|c: char| !is_key_char(c)).unwrap_or(after.len());
            out.push_str(&rest[..rest.len() - after.len()]);
            out.push_str(REDACTED);
            rest = &after[end..];
            continue;
        }
        let at_word_start = out
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_ascii_alphanumeric());
        if at_word_start && let Some(len) = key_len(rest) {
            out.push_str(REDACTED);
            rest = &rest[len..];
            continue;
        }
        let step = rest.chars().next().map_or(1, char::len_utf8);
        out.push_str(&rest[..step]);
        rest = &rest[step..];
    }
    out
}

/// `rest` after a case-insensitive `bearer ` prefix at a word boundary.
fn strip_bearer(rest: &str) -> Option<&str> {
    let head = rest.get(..7)?;
    if !head.eq_ignore_ascii_case("bearer ") {
        return None;
    }
    let after = &rest[7..];
    let trimmed = after.trim_start_matches(' ');
    // `Bearer Bearer <token>`: the inner word is not the token; the scan
    // reaches the inner `Bearer ` on its own.
    let repeated = trimmed
        .get(..7)
        .is_some_and(|word| word.eq_ignore_ascii_case("bearer "));
    (!repeated && trimmed.starts_with(is_key_char)).then_some(trimmed)
}

/// Byte length of a key-shaped word at the start of `rest`.
fn key_len(rest: &str) -> Option<usize> {
    let prefix = KEY_PREFIXES
        .iter()
        .find(|prefix| rest.starts_with(**prefix))?;
    let tail = &rest[prefix.len()..];
    let tail_len = tail.find(|c: char| !is_key_char(c)).unwrap_or(tail.len());
    (tail_len >= MIN_TAIL).then_some(prefix.len() + tail_len)
}

/// Replaces the home directory, in either separator spelling, with `~`.
fn without_home(value: &str, home: Option<&str>) -> String {
    let Some(home) = home.map(|home| home.trim_end_matches(['/', '\\'])) else {
        return value.to_owned();
    };
    if home.is_empty() {
        return value.to_owned();
    }
    let mut out = value.replace(home, "~");
    let forward = home.replace('\\', "/");
    if forward != home {
        out = out.replace(&forward, "~");
    }
    out
}
