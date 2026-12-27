//! The first look at a file, before the library sees it: every compressed
//! stream found in its bytes is opened inside a bound. That includes the
//! file's own index, which the library opens as soon as it is given the file.
//!
//! This reads bytes, not objects, so a file can be written to hide a stream
//! from it. The second look (`parts`) goes by the library's own view, and the
//! process's memory limit holds behind both.

use hayro_interpret::hayro_syntax::Filter;

use super::filters::{Trouble, opened};
use crate::documents::Refusal;
use crate::documents::limits::{MAX_OPENED_BYTES, MAX_OPENED_PICTURES, MAX_STREAM_BYTES};

/// Looks at every stream. True when one of them is damaged. A picture that
/// opens to more than the bound is emptied in place, since its pixels are never
/// read; anything else that does refuses the file.
pub(super) fn check(file: &mut [u8]) -> Result<bool, Refusal> {
    let encrypted = find(file, b"/Encrypt", 0).is_some();
    let (mut spent, mut spent_on_pictures) = (0usize, 0usize);
    let mut damaged = false;
    let mut from = 0;
    while let Some(stream) = next(file, from) {
        from = stream.end;
        let data = &file[stream.start..stream.end];
        let filters = stream.filters.unwrap_or_else(|| guessed(data));
        if filters.is_empty() {
            continue;
        }
        if stream.picture {
            let size = if spent_on_pictures > MAX_OPENED_PICTURES {
                Err(Trouble::TooLarge)
            } else {
                opened(data, &filters, MAX_STREAM_BYTES)
            };
            match size {
                Ok(size) => spent_on_pictures += size,
                Err(Trouble::TooLarge) => file[stream.start..stream.end].fill(0),
                Err(Trouble::Damaged) => {}
            }
            continue;
        }
        match opened(data, &filters, MAX_STREAM_BYTES) {
            Ok(size) => spent += size,
            Err(Trouble::TooLarge) => return Err(Refusal::Swells),
            // Locked streams are noise until the library unlocks them; the
            // index is never locked.
            Err(Trouble::Damaged) => damaged |= !encrypted || stream.index,
        }
        if spent > MAX_OPENED_BYTES {
            return Err(Refusal::Swells);
        }
    }
    Ok(damaged)
}

struct Found {
    start: usize,
    end: usize,
    /// `None` when the names could not be read here.
    filters: Option<Vec<Filter>>,
    picture: bool,
    index: bool,
}

/// The next stream at or after `from`.
fn next(file: &[u8], from: usize) -> Option<Found> {
    let mut at = from;
    loop {
        let word = find(file, b"stream", at)?;
        at = word + b"stream".len();
        if file[..word].ends_with(b"end") {
            continue;
        }
        let start = match file.get(at..) {
            Some([b'\r', b'\n', ..]) => at + 2,
            Some([b'\r' | b'\n', ..]) => at + 1,
            _ => continue,
        };
        // Its dictionary stands between the last stream and this one.
        let before = &file[from..word];
        let dictionary = &before[rfind(before, b"obj").unwrap_or(0)..];
        return Some(Found {
            start,
            end: end_of(file, start, dictionary),
            filters: filters_of(dictionary),
            picture: names(dictionary, b"/Subtype").first() == Some(&&b"Image"[..]),
            index: names(dictionary, b"/Type").first() == Some(&&b"XRef"[..]),
        });
    }
}

/// The stated length where the end mark follows it, else the next end mark.
fn end_of(file: &[u8], start: usize, dictionary: &[u8]) -> usize {
    let stated = after(dictionary, b"/Length").and_then(|rest| {
        let rest = rest.trim_ascii_start();
        let digits = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
        let length: usize = std::str::from_utf8(&rest[..digits]).ok()?.parse().ok()?;
        let end = start.checked_add(length)?;
        let tail = file.get(end..)?.trim_ascii_start();
        tail.starts_with(b"endstream").then_some(end)
    });
    stated
        .or_else(|| find(file, b"endstream", start))
        .unwrap_or(file.len())
}

fn filters_of(dictionary: &[u8]) -> Option<Vec<Filter>> {
    if after(dictionary, b"/Filter").is_none() {
        // An escaped name may be the key.
        return find(dictionary, b"#", 0).is_none().then(Vec::new);
    }
    let named = names(dictionary, b"/Filter");
    if named.is_empty() {
        return None;
    }
    named.into_iter().map(filter).collect()
}

fn filter(name: &[u8]) -> Option<Filter> {
    Some(match name {
        b"FlateDecode" | b"Fl" => Filter::FlateDecode,
        b"LZWDecode" | b"LZW" => Filter::LzwDecode,
        b"RunLengthDecode" | b"RL" => Filter::RunLengthDecode,
        b"ASCII85Decode" | b"A85" => Filter::Ascii85Decode,
        b"ASCIIHexDecode" | b"AHx" => Filter::AsciiHexDecode,
        b"Crypt" => Filter::Crypt,
        b"DCTDecode" | b"DCT" => Filter::DctDecode,
        b"JPXDecode" => Filter::JpxDecode,
        b"JBIG2Decode" => Filter::Jbig2Decode,
        b"CCITTFaxDecode" | b"CCF" => Filter::CcittFaxDecode,
        _ => return None,
    })
}

/// A stream whose filter is named somewhere else: how most of them start.
fn guessed(data: &[u8]) -> Vec<Filter> {
    match data {
        [first, second, ..]
            if first & 0x0f == 8
                && (u16::from(*first) << 8 | u16::from(*second)).is_multiple_of(31) =>
        {
            vec![Filter::FlateDecode]
        }
        _ => Vec::new(),
    }
}

/// The names that follow a key: one, or those of a list.
fn names<'a>(dictionary: &'a [u8], key: &[u8]) -> Vec<&'a [u8]> {
    let Some(rest) = after(dictionary, key) else {
        return Vec::new();
    };
    let mut rest = rest.trim_ascii_start();
    let list = rest.first() == Some(&b'[');
    if list {
        rest = &rest[1..];
    }
    let mut found = Vec::new();
    while let [b'/', tail @ ..] = rest.trim_ascii_start() {
        let length = tail.iter().take_while(|byte| in_name(**byte)).count();
        found.push(&tail[..length]);
        rest = &tail[length..];
        if !list {
            break;
        }
    }
    found
}

fn in_name(byte: u8) -> bool {
    !byte.is_ascii_whitespace() && byte != 0 && !b"/[]<>()%{}".contains(&byte)
}

/// What stands after a key, and not after a longer one that starts like it.
fn after<'a>(dictionary: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let mut from = 0;
    loop {
        let at = find(dictionary, key, from)?;
        from = at + key.len();
        let rest = &dictionary[from..];
        if !rest.first().is_some_and(|byte| in_name(*byte)) {
            return Some(rest);
        }
    }
}

pub(super) fn find(bytes: &[u8], wanted: &[u8], from: usize) -> Option<usize> {
    let first = *wanted.first()?;
    let mut at = from;
    loop {
        at += bytes.get(at..)?.iter().position(|byte| *byte == first)?;
        if bytes[at..].starts_with(wanted) {
            return Some(at);
        }
        at += 1;
    }
}

pub(super) fn rfind(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    bytes
        .windows(wanted.len())
        .rposition(|window| window == wanted)
}

#[cfg(test)]
#[path = "streams_tests.rs"]
mod tests;
