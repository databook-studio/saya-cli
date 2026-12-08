//! `@` mentions in the composer: what the list offers and how a pick is written.
//!
//! One reading for the surface that has a list. The full-screen surface offers
//! the workspace's files (and the connected database's tables) above the
//! composer and inserts the `@path` the operator picks; the line front has no
//! list, and `@path` there is plain text it expands the same way on send. What a
//! sent message carries for each mention is [`super::mention_attach`]'s.
//!
//! **The files are the file tools' own listing.** [`candidates`] runs the
//! bounded glob walk the `glob` tool runs, so a path the tool would not list —
//! ignored by `.gitignore`, private by the shared privacy rule — is a path the
//! list never offers; [`keep_listable`] states the privacy rule again at the
//! end, so the list holds no path the read tool would refuse even if a walk
//! let one through.
//!
//! **The walk is bounded** by entries ([`WALK_ENTRIES`]), by the paths it holds
//! ([`HELD_PATHS`], the harness's own match ceiling) and by time
//! ([`WALK_BUDGET`]). A walk that stopped early says so ([`Listing::more`]),
//! and the list asks again with what has been typed.

use std::time::Duration;

use saya_harness::workspace::{
    SearchEntry, SearchKind, SearchLimits, SearchMatch, SearchQuery, Workspace,
};

/// The most directory entries one walk visits.
pub(crate) const WALK_ENTRIES: usize = 5_000;

/// The most paths one walk holds: the harness's ceiling on one search's matches.
pub(crate) const HELD_PATHS: usize = 500;

/// How long one walk may run before it keeps what it reached.
pub(crate) const WALK_BUDGET: Duration = Duration::from_millis(200);

/// The bounds one walk runs under.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) entries: usize,
    pub(crate) held: usize,
    pub(crate) budget: Duration,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            entries: WALK_ENTRIES,
            held: HELD_PATHS,
            budget: WALK_BUDGET,
        }
    }
}

/// What one walk found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Listing {
    /// The workspace-relative paths the walk held, sorted.
    pub(crate) paths: Vec<String>,
    /// Whether a bound ended the walk before it reached every path.
    pub(crate) more: bool,
}

/// The path being typed after an `@` at the end of `text`, when there is one:
/// the list is open exactly while this answers.
pub(crate) fn query(text: &str) -> Option<&str> {
    let start = text
        .char_indices()
        .rev()
        .take_while(|(_, character)| !character.is_whitespace())
        .last()
        .map(|(index, _)| index)?;
    let token = &text[start..];
    let path = token.strip_prefix('@')?;
    match start == 0 {
        true => Some(path),
        // A mention starts a word: `mail@saya.dev` is an address, not a path.
        false => {
            let before = text[..start].chars().next_back()?;
            before.is_whitespace().then_some(path)
        }
    }
}

/// `text` with the mention being typed replaced by `path`, and a space after
/// it so the next word starts a word.
pub(crate) fn accepted(text: &str, path: &str) -> String {
    let Some(typed) = query(text) else {
        return text.to_owned();
    };
    let keep = text.len() - typed.len() - '@'.len_utf8();
    format!("{}@{path} ", &text[..keep])
}

/// The glob a walk narrowed to `typed` runs: a fragment with a `/` names a path
/// prefix at any depth, one without names part of a file name. Empty lists all.
pub(crate) fn pattern_for(typed: &str) -> String {
    match (typed.is_empty(), typed.contains('/')) {
        (true, _) => "**/*".to_owned(),
        (false, true) => format!("**/{typed}*"),
        (false, false) => format!("**/*{typed}*"),
    }
}

/// The version-control metadata directories the list never offers.
const VCS_DIRECTORIES: [&str; 4] = [".git", ".hg", ".svn", ".jj"];

/// Whether a component of `path` names version-control metadata (a directory,
/// or the `.git` file a worktree or submodule keeps).
fn in_vcs_metadata(path: &str) -> bool {
    path.split('/').any(|part| VCS_DIRECTORIES.contains(&part))
}

/// `paths` without any the read tool would refuse or that sit in
/// version-control metadata.
pub(crate) fn keep_listable(paths: Vec<String>) -> Vec<String> {
    paths
        .into_iter()
        .filter(|path| !saya_harness::workspace::private_path(path) && !in_vcs_metadata(path))
        .collect()
}

/// The files of the run's workspace the file tools would list, under the
/// default bounds, narrowed to `typed` (empty lists everything).
pub(crate) fn candidates(workspace: &Workspace, typed: &str) -> Listing {
    walk(workspace, typed, Bounds::default())
}

/// [`candidates`] under explicit bounds.
pub(crate) fn walk(workspace: &Workspace, typed: &str, bounds: Bounds) -> Listing {
    let query = SearchQuery {
        kind: SearchKind::Glob,
        pattern: pattern_for(typed),
        path: String::new(),
        include: None,
        regex: false,
        case_insensitive: true,
        entry: Some(SearchEntry::File),
        grep: Default::default(),
        // The root's metadata is pruned in the walk so it fills neither the
        // entry nor the held bound; deeper ones are dropped by `keep_listable`.
        private_prefixes: VCS_DIRECTORIES.map(str::to_owned).to_vec(),
    };
    let limits = SearchLimits {
        entries: bounds.entries,
        matches: bounds.held,
        timeout: bounds.budget,
        ..SearchLimits::default()
    };
    let cancellation = saya_agent::CancellationToken::new();
    match workspace.search_controlled(&query, &limits, &cancellation) {
        Ok(outcome) => {
            let more = outcome.truncated || outcome.omitted > 0;
            let paths = outcome
                .matches
                .into_iter()
                .map(|found| match found {
                    SearchMatch::Path(path)
                    | SearchMatch::Line { path, .. }
                    | SearchMatch::Count { path, .. } => path,
                })
                .collect();
            Listing {
                paths: keep_listable(paths),
                more,
            }
        }
        Err(_) => Listing::default(),
    }
}

#[cfg(test)]
#[path = "mentions_tests.rs"]
mod tests;

#[cfg(all(test, unix))]
#[path = "mentions_walk_tests.rs"]
mod walk_tests;
