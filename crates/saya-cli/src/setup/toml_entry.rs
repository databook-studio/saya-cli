//! Replaces or removes one `[<table>.<name>]` entry of a hand-written TOML
//! file, whichever way the file spells it, by cutting only its own lines.
//! Every comment stays, every other line stays byte for byte, and the result
//! is parsed and compared with what was meant before it is accepted.

use std::ops::Range;

use toml::de::{DeTable, DeValue};

#[cfg(test)]
#[path = "toml_entry_tests.rs"]
mod tests;

const REFUSED: &str = "the file spells this table in a way that cannot be edited safely";

/// The key and value spans of every key-value line, with the key path.
struct Leaf {
    path: Vec<String>,
    key_start: usize,
    value: Range<usize>,
}

/// `text` with `table.name` replaced by `block` (the entry's own header and
/// lines), or removed for `None`.
pub(super) fn rewrite(
    text: &str,
    table: &str,
    name: &str,
    block: Option<&str>,
) -> Result<String, String> {
    let root = DeTable::parse(text).map_err(|_| "the file does not parse".to_owned())?;
    let mut leaves = Vec::new();
    collect(text, root.get_ref(), &mut Vec::new(), &mut leaves);
    let ours = |path: &[String]| path.len() >= 2 && path[0] == table && path[1] == name;
    // The whole table (or the entry's own parent) written as one value.
    if leaves
        .iter()
        .any(|leaf| leaf.path.len() < 2 && leaf.path.first().is_some_and(|first| first == table))
    {
        return Err(REFUSED.to_owned());
    }
    let mut cuts: Vec<(Range<usize>, bool)> = leaves
        .iter()
        .filter(|leaf| ours(&leaf.path))
        .map(|leaf| {
            let range = line_start(text, leaf.key_start)..line_end(text, leaf.value.end);
            (range, false)
        })
        .collect();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let inside = leaves
            .iter()
            .any(|leaf| leaf.value.start < at && at < leaf.value.end);
        if !inside && line.trim_start().starts_with('[') && ours(&header_path(line)) {
            cuts.push((at..at + line.len(), true));
        }
        at += line.len();
    }
    cuts.sort_by_key(|(range, _)| range.start);
    // A new header may only stand where a header stood: elsewhere it would
    // take over the keys that follow.
    let place = cuts
        .first()
        .filter(|(_, header)| *header)
        .map(|(range, _)| range.start);
    let mut out = String::new();
    let mut done = 0;
    for (range, _) in &cuts {
        if range.start < done {
            continue;
        }
        out.push_str(&text[done..range.start]);
        for comment in comments(&text[range.clone()]) {
            out.push_str(comment);
            out.push('\n');
        }
        if place == Some(range.start)
            && let Some(block) = block
        {
            out.push_str(block);
        }
        done = range.end;
    }
    out.push_str(&text[done..]);
    if place.is_none()
        && let Some(block) = block
    {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(block);
    }
    verify(text, &out, table, name, block)?;
    Ok(out)
}

/// Accepts `after` only when it means `before` with that one entry changed.
fn verify(
    before: &str,
    after: &str,
    table: &str,
    name: &str,
    block: Option<&str>,
) -> Result<(), String> {
    let parse = |text: &str| text.parse::<toml::Table>().map_err(|_| REFUSED.to_owned());
    let entry = |mut file: toml::Table| {
        let found = file
            .get_mut(table)
            .and_then(toml::Value::as_table_mut)
            .and_then(|all| all.remove(name));
        if file
            .get(table)
            .and_then(toml::Value::as_table)
            .is_some_and(toml::Table::is_empty)
        {
            file.remove(table);
        }
        (file, found)
    };
    let (rest, _) = entry(parse(before)?);
    let (left, found) = entry(parse(after)?);
    let wanted = match block {
        Some(block) => entry(parse(block)?).1,
        None => None,
    };
    (rest == left && found == wanted)
        .then_some(())
        .ok_or_else(|| REFUSED.to_owned())
}

fn collect(text: &str, table: &DeTable<'_>, path: &mut Vec<String>, leaves: &mut Vec<Leaf>) {
    for (key, value) in table.iter() {
        path.push(key.get_ref().to_string());
        let span = value.span();
        match value.get_ref() {
            // Header and dotted tables are walked; an inline table is a value.
            DeValue::Table(inner) if !text[span.clone()].starts_with('{') => {
                collect(text, inner, path, leaves);
            }
            _ => leaves.push(Leaf {
                path: path.clone(),
                key_start: key.span().start,
                value: span,
            }),
        }
        path.pop();
    }
}

/// The table path a `[a.b]` line names.
fn header_path(line: &str) -> Vec<String> {
    let mut path = Vec::new();
    let Ok(parsed) = DeTable::parse(line) else {
        return path;
    };
    let mut table = Some(parsed.get_ref());
    while let Some((key, value)) = table.and_then(|table| table.iter().next()) {
        path.push(key.get_ref().to_string());
        table = match value.get_ref() {
            DeValue::Table(inner) => Some(inner),
            _ => None,
        };
    }
    path
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |found| found + 1)
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..]
        .find('\n')
        .map_or(text.len(), |found| at + found + 1)
}

/// The comments in a run of whole lines, strings skipped over.
fn comments(lines: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = lines;
    while let Some(at) = rest.find(['#', '"', '\'']) {
        rest = &rest[at..];
        if rest.starts_with('#') {
            let end = rest.find('\n').unwrap_or(rest.len());
            found.push(rest[..end].trim_end());
            rest = &rest[end..];
            continue;
        }
        let quote = ["\"\"\"", "'''", "\"", "'"]
            .into_iter()
            .find(|quote| rest.starts_with(quote))
            .unwrap_or("\"");
        let mut from = quote.len();
        let end = loop {
            let Some(next) = rest.get(from..).and_then(|tail| tail.find(quote)) else {
                break rest.len();
            };
            let close = from + next;
            let escapes = rest[..close].bytes().rev().take_while(|b| *b == b'\\');
            if quote.starts_with('"') && escapes.count() % 2 == 1 {
                from = close + 1;
                continue;
            }
            break close + quote.len();
        };
        rest = &rest[end..];
    }
    found
}
