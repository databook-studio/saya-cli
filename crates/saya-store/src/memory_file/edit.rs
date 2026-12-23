//! The changes to a parsed file. Each one touches only the lines it names.

use saya_types::{MAX_PREFERENCE_RECALL_BYTES, MAX_PROJECT_PREFERENCES, PreferenceId};

use super::document::{Document, Kind, Line};
use super::{Added, MemoryError, MemoryItem, MemoryScope, id_of};

/// The header a new file starts with.
const HEADER: [&str; 2] = [
    "# Memory",
    "Choices SAYA remembers for you. Edit or delete any line.",
];

pub(super) fn add(
    document: &mut Document,
    scope: &MemoryScope,
    text: &str,
    replaces: Option<&str>,
) -> Result<Added, MemoryError> {
    let items = document.items();
    let item = MemoryItem {
        id: id_of(scope, text),
        scope: scope.clone(),
        text: text.to_owned(),
    };
    let replaces = replaces.map(str::trim);
    if replaces.is_some_and(|old| !holds(document, scope, old)) {
        return Err(MemoryError::NotHeld);
    }
    let old = replaces.filter(|old| *old != text);
    if holds(document, scope, text) {
        if let Some(old) = old {
            remove(document, |held, line| held == scope && line == old);
        }
        return Ok(Added {
            item,
            added: false,
            replaced: old.is_some(),
        });
    }
    let held = items.iter().filter(|held| &held.scope == scope);
    let (count, bytes) = held
        .filter(|held| Some(held.text.as_str()) != old)
        .fold((0, 0), |(count, bytes), held| {
            (count + 1, bytes + held.text.len())
        });
    if count >= MAX_PROJECT_PREFERENCES {
        return Err(MemoryError::TooMany);
    }
    if bytes + text.len() > MAX_PREFERENCE_RECALL_BYTES {
        return Err(MemoryError::TooMuchText);
    }
    match old {
        Some(old) => swap(document, scope, old, text),
        None => append(document, scope, text),
    }
    Ok(Added {
        item,
        added: true,
        replaced: old.is_some(),
    })
}

pub(super) fn edit(
    document: &mut Document,
    id: &PreferenceId,
    text: &str,
) -> Result<MemoryItem, MemoryError> {
    let found = document.items().into_iter().find(|item| &item.id == id);
    let found = found.ok_or(MemoryError::NotFound)?;
    let added = add(document, &found.scope, text, Some(&found.text))?;
    Ok(added.item)
}

pub(super) fn forget(document: &mut Document, id: &PreferenceId) -> bool {
    let Some(found) = document.items().into_iter().find(|item| &item.id == id) else {
        return false;
    };
    remove(document, |scope, text| {
        scope == &found.scope && text == found.text
    });
    true
}

pub(super) fn forget_all(document: &mut Document, scope: &MemoryScope) -> usize {
    let items = document.items();
    let count = items.iter().filter(|item| &item.scope == scope).count();
    remove(document, |held, _| held == scope);
    count
}

/// Appends one line under `scope`, opening the section when there is none.
pub(super) fn append(document: &mut Document, scope: &MemoryScope, text: &str) {
    let eol = document.eol();
    let line = |body: String, kind: Kind| Line {
        raw: format!("{body}{eol}"),
        kind,
    };
    let item = line(
        format!("- {text}"),
        Kind::Item(scope.clone(), text.to_owned()),
    );
    let last = document
        .lines
        .iter()
        .rposition(|line| matches!(&line.kind, Kind::Item(held, _) if held == scope))
        .or_else(|| {
            document
                .lines
                .iter()
                .rposition(|line| line.kind == Kind::Heading(scope.clone()))
        });
    if let Some(mut at) = last {
        // A hand-written continuation stays with the line above it.
        while document.lines.get(at + 1).is_some_and(continues) {
            at += 1;
        }
        end_line(&mut document.lines[at], eol);
        document.lines.insert(at + 1, item);
        return;
    }
    if document.lines.is_empty() {
        for body in HEADER {
            document.lines.push(line(body.to_owned(), Kind::Other));
        }
    }
    if let Some(last) = document.lines.last_mut() {
        end_line(last, eol);
    }
    if document
        .lines
        .last()
        .is_some_and(|l| !l.raw.trim().is_empty())
    {
        document.lines.push(line(String::new(), Kind::Other));
    }
    let name = match scope {
        MemoryScope::Everywhere => "Everywhere",
        MemoryScope::Project(root) => root,
    };
    document
        .lines
        .push(line(format!("## {name}"), Kind::Heading(scope.clone())));
    document.lines.push(item);
}

fn continues(line: &Line) -> bool {
    line.kind == Kind::Other && line.raw.starts_with([' ', '\t']) && !line.raw.trim().is_empty()
}

fn end_line(line: &mut Line, eol: &str) {
    if !line.raw.ends_with('\n') {
        line.raw.push_str(eol);
    }
}

fn holds(document: &Document, scope: &MemoryScope, text: &str) -> bool {
    document
        .items()
        .iter()
        .any(|item| &item.scope == scope && item.text == text)
}

/// Puts `text` where the first `old` line stands and drops its repeats.
fn swap(document: &mut Document, scope: &MemoryScope, old: &str, text: &str) {
    let is_old =
        |line: &Line| matches!(&line.kind, Kind::Item(held, body) if held == scope && body == old);
    let Some(at) = document.lines.iter().position(is_old) else {
        return append(document, scope, text);
    };
    let line = &mut document.lines[at];
    let ending = &line.raw[line.raw.trim_end_matches(['\n', '\r']).len()..];
    line.raw = format!("- {text}{ending}");
    line.kind = Kind::Item(scope.clone(), text.to_owned());
    remove(document, |held, body| held == scope && body == old);
}

/// Takes out the lines `goes` names, and the heading of a section that leaves
/// with nothing under it, with the blank line before that heading.
fn remove(document: &mut Document, goes: impl Fn(&MemoryScope, &str) -> bool) {
    let lines = &document.lines;
    let goes = |line: &Line| matches!(&line.kind, Kind::Item(scope, text) if goes(scope, text));
    let blank = |line: &Line| line.raw.trim().is_empty();
    let mut out: Vec<bool> = lines.iter().map(&goes).collect();
    for (at, line) in lines.iter().enumerate() {
        if !matches!(line.kind, Kind::Heading(_)) {
            continue;
        }
        let under = lines[at + 1..].iter().take_while(|line| !heads(line));
        let emptied = under.clone().any(&goes) && under.clone().all(|l| goes(l) || blank(l));
        if emptied {
            out[at] = true;
            if at > 0 && blank(&lines[at - 1]) {
                out[at - 1] = true;
            }
        }
    }
    let mut out = out.into_iter();
    document.lines.retain(|_| out.next() != Some(true));
}

/// Whether `line` starts a section, one Saya knows or the person's own.
fn heads(line: &Line) -> bool {
    line.raw.starts_with("## ") || line.raw.starts_with("# ")
}
