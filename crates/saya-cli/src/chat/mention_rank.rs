//! The `@` list's ordering: which tables and files a typed fragment offers, and
//! in what order.
//!
//! A fragment is a case-insensitive substring of the name. A match that starts a
//! path segment (`ma` in `src/main.rs`, a table's own name) ranks before one
//! inside a word; ties go to the shorter name, then to the name itself, so the
//! order never shuffles under the operator's finger. Tables come first, files
//! after, and the whole list is cut to the caller's limit.

/// What a row names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MentionKind {
    Table,
    File,
}

/// One row of the `@` list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MentionRow {
    pub(crate) kind: MentionKind,
    pub(crate) text: String,
}

/// The most rows the list shows at once.
pub(crate) const MAX_SHOWN: usize = 200;

/// Tables, then files, that `query` matches, best first, at most `limit` rows.
pub(crate) fn rank(
    tables: &[String],
    files: &[String],
    query: &str,
    limit: usize,
) -> Vec<MentionRow> {
    let needle = query.to_lowercase();
    let mut rows: Vec<MentionRow> = [(MentionKind::Table, tables), (MentionKind::File, files)]
        .into_iter()
        .flat_map(|(kind, names)| {
            let mut scored: Vec<(u8, &String)> = names
                .iter()
                .filter_map(|name| tier(name, &needle).map(|tier| (tier, name)))
                .collect();
            scored.sort_by(|left, right| {
                left.0
                    .cmp(&right.0)
                    .then_with(|| left.1.len().cmp(&right.1.len()))
                    .then_with(|| left.1.cmp(right.1))
            });
            scored.into_iter().map(move |(_, name)| MentionRow {
                kind,
                text: name.clone(),
            })
        })
        .collect();
    rows.truncate(limit);
    rows
}

/// 0 when `needle` starts a path segment of `name`, 1 when it only sits inside
/// one, `None` when the name does not hold it.
fn tier(name: &str, needle: &str) -> Option<u8> {
    let lower = name.to_lowercase();
    let mut found = None;
    for (at, _) in lower.match_indices(needle) {
        if at == 0 || lower[..at].ends_with('/') {
            return Some(0);
        }
        found = Some(1);
    }
    found
}

#[cfg(test)]
#[path = "mention_rank_tests.rs"]
mod tests;
