//! The file's own index: a table that says where each object starts. The
//! library repairs a bad one without a word, so what it lost is found here.

use std::collections::HashSet;

use super::streams::{find, rfind};

/// The most older tables followed.
const MOST_TABLES: usize = 64;

/// Whether the file ends before its index, or the index names an object that
/// is nowhere in the file. An index kept in a compressed stream is checked with
/// the other streams, and what it names by `parts`.
pub(super) fn damaged(file: &[u8]) -> bool {
    let Some(last) = rfind(file, b"startxref") else {
        return true;
    };
    let Some((mut at, _)) = number(&file[last + b"startxref".len()..]) else {
        return true;
    };
    // Offsets count from the header, which may not be the first byte.
    let shift = find(file, b"%PDF-", 0).unwrap_or(0);
    let mut listed: HashSet<usize> = HashSet::new();
    let mut settled: HashSet<usize> = HashSet::new();
    let mut seen: HashSet<usize> = HashSet::new();
    while seen.len() < MOST_TABLES && seen.insert(at) {
        let table = [at, at.saturating_add(shift)]
            .into_iter()
            .filter_map(|at| file.get(at..))
            .map(<[u8]>::trim_ascii_start)
            .find(|rest| rest.starts_with(b"xref"));
        let Some(table) = table else {
            // A stream, or a table that is not where it is said to be.
            let index_there = [at, at.saturating_add(shift)]
                .into_iter()
                .any(|at| file.get(at..).is_some_and(starts_object));
            if !index_there {
                return true;
            }
            break;
        };
        let older = read_table(&table[b"xref".len()..], &mut listed, &mut settled);
        match older {
            Some(older) => at = older,
            None => break,
        }
    }
    if listed.is_empty() {
        return false;
    }
    let present = objects(file);
    listed.iter().any(|number| !present.contains(number))
}

/// Reads one table: the objects in use that no newer table settled, and where
/// the older table stands.
fn read_table(
    table: &[u8],
    listed: &mut HashSet<usize>,
    settled: &mut HashSet<usize>,
) -> Option<usize> {
    let mut rest = table;
    while let Some((first, tail)) = number(rest) {
        let (count, tail) = number(tail)?;
        rest = tail;
        for object in first..first.saturating_add(count) {
            let (offset, tail) = number(rest)?;
            let (_, tail) = number(tail)?;
            let tail = tail.trim_ascii_start();
            let in_use = tail.first() == Some(&b'n');
            rest = tail.get(1..)?;
            // Some writers list the numbers they left out at the file's start.
            if settled.insert(object) && in_use && offset != 0 {
                listed.insert(object);
            }
        }
    }
    let trailer = rest.trim_ascii_start().strip_prefix(b"trailer")?;
    let trailer = &trailer[..find(trailer, b"startxref", 0).unwrap_or(trailer.len())];
    let older = find(trailer, b"/Prev", 0)?;
    number(&trailer[older + b"/Prev".len()..]).map(|(at, _)| at)
}

fn number(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let bytes = bytes.trim_ascii_start();
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    let value = std::str::from_utf8(&bytes[..digits]).ok()?.parse().ok()?;
    Some((value, &bytes[digits..]))
}

fn starts_object(bytes: &[u8]) -> bool {
    number(bytes)
        .and_then(|(_, rest)| number(rest))
        .is_some_and(|(_, rest)| rest.trim_ascii_start().starts_with(b"obj"))
}

/// The number of every object that starts somewhere in the file.
fn objects(file: &[u8]) -> HashSet<usize> {
    let mut found = HashSet::new();
    let mut from = 0;
    while let Some(at) = find(file, b"obj", from) {
        from = at + b"obj".len();
        let head = file[..at].trim_ascii_end();
        let head = strip_digits(head).map(<[u8]>::trim_ascii_end);
        let Some(head) = head else { continue };
        let Some(before) = strip_digits(head) else {
            continue;
        };
        if let Some((number, _)) = number(&head[before.len()..]) {
            found.insert(number);
        }
    }
    found
}

/// The bytes before a trailing number, when there is one.
fn strip_digits(bytes: &[u8]) -> Option<&[u8]> {
    let digits = bytes
        .iter()
        .rev()
        .take_while(|b| b.is_ascii_digit())
        .count();
    (digits > 0).then(|| &bytes[..bytes.len() - digits])
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
