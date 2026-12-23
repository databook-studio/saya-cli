//! The palette's ranking: a query in, the catalogue rows it matches out.
//!
//! The palette keeps no command list of its own. Every row is read from
//! [`catalog::CATALOGUE`], filtered to the rows the `/help` listing carries
//! (`listed`), is not hidden (`hidden`) and the TUI can run (`surfaces`), and
//! scored with the same fuzzy matcher the `/` popup uses, so a name, a
//! description or a surface never has a second definition to drift from.
//!
//! A query is matched against every spelling a command answers to: the
//! canonical name first, then its aliases. An alias that scores *better* than
//! the canonical name ranks the canonical command and is remembered, so the
//! pane can say which spelling found it — an operator who types `/approvals`
//! is shown `/mode`, because `/mode` is what the command is called.

use std::cmp::Reverse;

use crate::front::tui::invocables::SkillRow;
use crate::interactive::tui::fuzzy_score;
use crate::slash::catalog::{self, Category, CommandSpec, Surface};

/// One palette row: a catalogued command, the spelling that matched it, and
/// what the list row and the usage row say about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Entry<'a> {
    /// The canonical name, without the `/`.
    pub(crate) name: &'a str,
    /// The argument synopsis the `/help` listing prints.
    pub(crate) usage: &'a str,
    /// The catalogue's one-line description.
    pub(crate) summary: &'a str,
    /// The heading the `/help` listing files it under; `None` for a skill.
    pub(crate) category: Option<Category>,
    /// The alias spelling that matched, when the canonical name did not.
    pub(crate) alias: Option<&'static str>,
}

/// The rows `query` matches, best match first.
#[cfg(test)]
pub(crate) fn entries(query: &str) -> Vec<Entry<'static>> {
    entries_in(catalog::CATALOGUE, query)
}

/// The catalogue's matches and the session's `skills`, ranked together.
pub(crate) fn entries_with<'a>(query: &str, skills: &'a [SkillRow]) -> Vec<Entry<'a>> {
    let mut rows: Vec<Entry<'a>> = entries_in(catalog::CATALOGUE, query);
    let matched = skills.iter().filter_map(|skill| {
        score(&skill.name, query)?;
        Some(Entry {
            name: &skill.name,
            usage: &skill.usage,
            summary: &skill.summary,
            category: None,
            alias: None,
        })
    });
    rows.extend(matched);
    // Stable: the catalogue keeps its order within a rank, and skills follow it.
    rows.sort_by_key(|entry| rank(entry, query));
    rows
}

/// The everyday commands, in the order the palette opens on them: the ones an
/// operator reaches for between turns, before the long-running job verbs.
const EVERYDAY: [&str; 10] = [
    "status", "model", "clear", "compact", "undo", "rewind", "export", "mode", "help", "sessions",
];

/// The rank of a command in the palette: a prefix match before a fuzzy one, the
/// everyday commands before the rest, and the job verbs last.
fn rank(entry: &Entry<'_>, query: &str) -> (u8, u8) {
    let asked = query.to_ascii_lowercase();
    let name = entry.name.to_ascii_lowercase();
    let prefix = if asked.is_empty() || name == asked {
        0
    } else if name.starts_with(&asked) {
        1
    } else {
        2
    };
    let bucket = match EVERYDAY.iter().position(|name| *name == entry.name) {
        Some(index) => index as u8,
        None if entry.category == Some(Category::Jobs) => EVERYDAY.len() as u8 + 1,
        None => EVERYDAY.len() as u8,
    };
    (prefix, bucket)
}

/// The rows `query` matches in `table`, best first.
///
/// A prefix match ranks above a fuzzy one, because the operator who typed the
/// start of a name means that name. Between matches of the same kind the
/// everyday commands lead in a fixed order and the job verbs close the list;
/// equal ranks keep the catalogue's order, so the listing does not shuffle
/// between two keystrokes.
pub(crate) fn entries_in(table: &[CommandSpec], query: &str) -> Vec<Entry<'static>> {
    let mut scored: Vec<((u8, u8), i32, usize, Entry)> = table
        .iter()
        .enumerate()
        .filter_map(|(order, spec)| {
            let (usage, _rank) = spec.listed?;
            if spec.hidden || !spec.surfaces.covers(Surface::Tui) {
                return None;
            }
            let (score, alias) = best(spec, query)?;
            let entry = Entry {
                name: spec.name,
                usage,
                summary: spec.description,
                category: Some(spec.category),
                alias,
            };
            let rank = rank(&entry, query);
            Some((rank, score, order, entry))
        })
        .collect();
    scored.sort_by_key(|((prefix, bucket), score, order, _)| {
        (*prefix, *bucket, Reverse(*score), *order)
    });
    scored.into_iter().map(|(_, _, _, entry)| entry).collect()
}

impl Entry<'_> {
    /// The heading its row is filed under.
    pub(crate) fn heading(&self) -> &'static str {
        self.category.map_or("Skills", Category::heading)
    }

    /// Whether the command asks for something the operator must supply.
    ///
    /// The synopsis says it: a `<placeholder>` or a bare choice word outside the
    /// `[…]` of an optional form is a required argument, while a command whose
    /// remaining forms are all bracketed — `/mode [ask|plan|…]`, `/chart [type]
    /// [path]` — runs as it is. A trailing note in parentheses (`/exit  (alias
    /// /quit)`) is prose, not a form.
    pub(crate) fn takes_arguments(&self) -> bool {
        // A skill takes words if the operator has them: the line is theirs to
        // finish.
        if self.category.is_none() {
            return true;
        }
        let synopsis = self
            .usage
            .strip_prefix('/')
            .and_then(|usage| usage.strip_prefix(self.name))
            .unwrap_or_default();
        let mut depth = 0usize;
        for token in synopsis.split_whitespace() {
            let mut required = String::new();
            for character in token.chars() {
                match character {
                    '[' => depth += 1,
                    ']' => depth = depth.saturating_sub(1),
                    _ if depth == 0 => required.push(character),
                    _ => {}
                }
            }
            let Some(first) = required.chars().next() else {
                continue;
            };
            if first == '<' || first.is_alphanumeric() {
                return true;
            }
        }
        false
    }
}

/// The best score any spelling of `spec` earns for `query`, and the alias that
/// earned it when the canonical name did not.
///
/// A spelling the query *is* outranks every spelling it merely begins: an
/// operator who types `mode` means `/mode`, not `/model`, and since the palette
/// is where a slash command is now typed, the command they named has to be the
/// row Enter stands on.
fn best(spec: &CommandSpec, query: &str) -> Option<(i32, Option<&'static str>)> {
    let mut best = score(spec.name, query).map(|score| (score, None));
    for candidate in spec.aliases {
        if let Some(score) = score(candidate.name, query)
            && best.is_none_or(|(found, _)| score > found)
        {
            best = Some((score, Some(candidate.name)));
        }
    }
    best
}

/// One spelling's score for `query`, with an exact match lifted clear of every
/// partial one.
fn score(spelling: &str, query: &str) -> Option<i32> {
    let score = fuzzy_score(spelling, query)?;
    Some(if spelling.eq_ignore_ascii_case(query) {
        score + EXACT
    } else {
        score
    })
}

/// What an exact spelling is worth on top of the matcher's own score: enough to
/// outrank a longer name the query is a prefix of, which the matcher scores the
/// same.
const EXACT: i32 = 1000;
