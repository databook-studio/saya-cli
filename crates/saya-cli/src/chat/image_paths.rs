//! The image paths an operator's own message names.
//!
//! Only the typed (or dropped, or pasted) text is read here — never a file's
//! content, a `!` command's output or a tool result — so every path found is
//! one the operator put in the message themselves. A terminal inserts a
//! dropped file as a quoted path, a path with backslash-escaped spaces, or a
//! `file://` URL; a mention is `@path`.

/// The most candidate paths one message is scanned for.
pub(crate) const MAX_CANDIDATES: usize = 16;

const EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// Whether the name ends in an image extension this build sends.
pub(crate) fn is_image_name(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        EXTENSIONS
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

/// The image paths `message` names, in order, without repeats.
pub(crate) fn candidates(message: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for token in tokens(message) {
        let path = clean(&token);
        if is_image_name(&path) && !found.contains(&path) {
            found.push(path);
            if found.len() == MAX_CANDIDATES {
                break;
            }
        }
    }
    found
}

/// Whitespace-separated tokens, where a quote opened at a token's start (after
/// an optional `@`) holds spaces to its close, and a backslash keeps the next
/// character literally.
fn tokens(message: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut chars = message.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (_, '\\') => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            (Some(open), c) if c == open => quote = None,
            (Some(_), c) => current.push(c),
            (None, '\'' | '"') if current.is_empty() || current == "@" => quote = Some(c),
            (None, c) if c.is_whitespace() => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            (None, c) => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// A token as a path: no `@`, no trailing prose punctuation, `file://` decoded.
fn clean(token: &str) -> String {
    let token = token.strip_prefix('@').unwrap_or(token);
    let token = token.trim_end_matches([',', ';', ':', '.', ')', ']', '}', '?', '!']);
    let token = token.trim_start_matches('(');
    match token.strip_prefix("file://") {
        Some(rest) => decode(rest.strip_prefix("localhost").unwrap_or(rest)),
        None => token.to_owned(),
    }
}

/// Percent-decoding of a file URL's path; a malformed escape stays as typed.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| char::from(b).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(h), Some(l)) = (
                bytes.get(i + 1).and_then(|b| hex(*b)),
                bytes.get(i + 2).and_then(|b| hex(*b)),
            )
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[path = "image_paths_tests.rs"]
mod tests;
