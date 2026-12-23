//! The file as lines: which are headings of a section Saya knows, which are
//! items of one, and which are the person's own and only ever copied.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use saya_types::{MAX_PREFERENCE_RECALL_BYTES, MAX_PROJECT_PREFERENCES};

use super::{MemoryItem, MemoryScope, id_of, screen};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    Heading(MemoryScope),
    /// A `- ` line of a known section, with its trimmed text.
    Item(MemoryScope, String),
    Other,
}

#[derive(Debug, Clone)]
pub(super) struct Line {
    /// The line with its ending, exactly as read.
    pub(super) raw: String,
    pub(super) kind: Kind,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Document {
    pub(super) lines: Vec<Line>,
}

impl Document {
    pub(super) fn parse(text: &str) -> Self {
        let mut section = None;
        // The text that ends a comment or a fence being skipped.
        let mut until: Option<&str> = None;
        let lines = text
            .split_inclusive('\n')
            .map(|raw| {
                let body = raw.trim_end_matches(['\n', '\r']);
                let body = body.strip_prefix('\u{feff}').unwrap_or(body);
                let kind = kind_of(body, &mut section, &mut until);
                Line {
                    raw: raw.to_owned(),
                    kind,
                }
            })
            .collect();
        Self { lines }
    }

    pub(super) fn render(&self) -> String {
        self.lines.iter().map(|line| line.raw.as_str()).collect()
    }

    /// The line ending the file uses.
    pub(super) fn eol(&self) -> &'static str {
        match self.lines.iter().find(|line| line.raw.ends_with('\n')) {
            Some(line) if line.raw.ends_with("\r\n") => "\r\n",
            _ => "\n",
        }
    }

    /// The choices that are read: screened, duplicates collapsed, and each
    /// section held to its count and byte bounds.
    pub(super) fn items(&self) -> Vec<MemoryItem> {
        let mut seen = HashSet::new();
        let mut held: HashMap<&MemoryScope, (usize, usize)> = HashMap::new();
        let mut items = Vec::new();
        for line in &self.lines {
            let Kind::Item(scope, text) = &line.kind else {
                continue;
            };
            let Some(text) = screen(text) else { continue };
            if !seen.insert((scope.clone(), text.clone())) {
                continue;
            }
            let (count, bytes) = held.entry(scope).or_default();
            if *count >= MAX_PROJECT_PREFERENCES
                || *bytes + text.len() > MAX_PREFERENCE_RECALL_BYTES
            {
                continue;
            }
            *count += 1;
            *bytes += text.len();
            items.push(MemoryItem {
                id: id_of(scope, &text),
                scope: scope.clone(),
                text,
            });
        }
        items
    }
}

fn kind_of(
    body: &str,
    section: &mut Option<MemoryScope>,
    until: &mut Option<&'static str>,
) -> Kind {
    let trimmed = body.trim_start();
    if let Some(end) = *until {
        let closed = match end {
            "-->" => body.contains(end),
            _ => trimmed.starts_with(end),
        };
        if closed {
            *until = None;
        }
        return Kind::Other;
    }
    if trimmed.starts_with("<!--") {
        if !trimmed.contains("-->") {
            *until = Some("-->");
        }
        return Kind::Other;
    }
    if let Some(fence) = ["```", "~~~"].into_iter().find(|f| trimmed.starts_with(f)) {
        *until = Some(fence);
        return Kind::Other;
    }
    if let Some(name) = body.strip_prefix("## ") {
        *section = scope_named(name.trim());
        return section.clone().map_or(Kind::Other, Kind::Heading);
    }
    if body == "#" || body.starts_with("# ") {
        *section = None;
        return Kind::Other;
    }
    let item = body.strip_prefix("- ").or_else(|| body.strip_prefix("* "));
    match (item, section) {
        (Some(text), Some(scope)) => Kind::Item(scope.clone(), text.trim().to_owned()),
        _ => Kind::Other,
    }
}

fn scope_named(name: &str) -> Option<MemoryScope> {
    if name == "Everywhere" {
        return Some(MemoryScope::Everywhere);
    }
    Path::new(name)
        .is_absolute()
        .then(|| MemoryScope::Project(name.to_owned()))
}
