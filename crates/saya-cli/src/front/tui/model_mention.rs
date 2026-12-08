//! The `@` list, while it is open: the connected database's tables and the
//! workspace files the file tools list, the row the arrows point at, and the one
//! key that puts a name in the composer.
//!
//! The files are gathered off the loop's thread (`Cmd::Mentions`) and arrive as
//! `Msg::Mentions`, so a slow walk never holds a frame. The full listing is
//! kept for the session and walked again only when a turn changed files; while a
//! walk stopped early, what is typed re-asks the walk narrowed to it. The
//! filtering and ranking are [`crate::chat::mention_rank`]'s.

use super::model::Model;
use crate::chat::mention_rank::{MAX_SHOWN, MentionRow, rank};
use crate::chat::mentions;

/// What one walk answered: the paths it held, for the fragment it was asked
/// about, and — on the full walk — the database's tables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MentionAnswer {
    /// The fragment the walk was narrowed to; empty for the full listing.
    pub(crate) asked: String,
    pub(crate) paths: Vec<String>,
    /// Whether a bound ended the walk before every path was reached.
    pub(crate) more: bool,
    /// The connected database's cached table names, on the full walk only.
    pub(crate) tables: Option<Vec<String>>,
}

/// The full listing kept for the session.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct MentionCache {
    pub(crate) paths: Vec<String>,
    pub(crate) more: bool,
    pub(crate) tables: Vec<String>,
}

/// The `@` completion's state while it is open.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Mention {
    /// The files the latest walk held, as it returned them.
    pub(crate) paths: Vec<String>,
    /// Whether that walk stopped at a bound.
    pub(crate) more: bool,
    /// The fragment the held paths were walked for.
    pub(crate) asked: String,
    /// Whether a walk has been asked for and has not arrived yet.
    pub(crate) waiting: bool,
    /// The row the arrows point at, inside the filtered rows.
    pub(crate) selected: usize,
}

impl Model {
    /// The `@` list, while it is open.
    pub(crate) fn mention(&self) -> Option<&Mention> {
        self.mention.as_ref()
    }

    /// The rows the open list offers for what is being typed, best first.
    pub(crate) fn mention_rows(&self) -> Vec<MentionRow> {
        let Some(list) = self.mention.as_ref() else {
            return Vec::new();
        };
        let query = mentions::query(self.composer()).unwrap_or_default();
        let tables = self.mention_cache.as_ref().map_or(&[][..], |c| &c.tables);
        rank(tables, &list.paths, query, MAX_SHOWN)
    }

    /// The name the open list would put in the composer now, if any.
    pub(crate) fn mention_chosen(&self) -> Option<String> {
        let rows = self.mention_rows();
        let list = self.mention.as_ref()?;
        rows.get(list.selected.min(rows.len().saturating_sub(1)))
            .map(|row| row.text.clone())
    }

    /// Opens the list for the mention being typed. Nothing to offer — no `@token`
    /// at the end of the composer — leaves it closed. Returns whether the files
    /// must be gathered now: not when the session already holds a listing that no
    /// turn has outdated.
    pub(crate) fn open_mention(&mut self) -> bool {
        if mentions::query(self.composer()).is_none() || self.mention.is_some() {
            return false;
        }
        if let (Some(cache), false) = (&self.mention_cache, self.mention_stale) {
            self.mention = Some(Mention {
                paths: cache.paths.clone(),
                more: cache.more,
                ..Mention::default()
            });
            return false;
        }
        self.mention = Some(Mention {
            waiting: true,
            ..Mention::default()
        });
        true
    }

    /// The fragment to walk again for, when what is typed has outrun a list the
    /// walk's bounds cut short. Never asks while a walk is in flight.
    pub(crate) fn renarrow(&mut self) -> Option<String> {
        let typed = mentions::query(self.composer())?.to_owned();
        let list = self.mention.as_ref()?;
        if list.waiting || typed == list.asked {
            return None;
        }
        let usable = self.mention_cache.as_ref().filter(|_| !self.mention_stale);
        if let Some(cache) = usable.filter(|cache| typed.is_empty() || !cache.more) {
            if !list.asked.is_empty() {
                let list = self.mention.as_mut()?;
                list.paths = cache.paths.clone();
                list.more = cache.more;
                list.asked = String::new();
            }
            return None;
        }
        if !list.more && !list.asked.is_empty() && typed.starts_with(&list.asked) {
            return None;
        }
        let list = self.mention.as_mut()?;
        list.asked = typed.clone();
        list.waiting = true;
        Some(typed)
    }

    /// Closes the list: a space, an Enter, an Esc, or a name accepted.
    pub(crate) fn close_mention(&mut self) {
        self.mention = None;
    }

    /// Marks the session's listing outdated: a turn changed files.
    pub(crate) fn outdate_mentions(&mut self) {
        self.mention_stale = true;
    }

    /// The walk's answer. One for a list the operator has closed, or for a
    /// fragment no longer typed, is dropped: an answer is only for what asked.
    /// Returns the fragment to walk next, when the answer leaves the list short
    /// of what is typed.
    pub(crate) fn fill_mentions(&mut self, answer: MentionAnswer) -> Option<String> {
        let list = self.mention.as_mut()?;
        if answer.asked != list.asked {
            return None;
        }
        if answer.asked.is_empty() {
            let tables = answer
                .tables
                .or_else(|| self.mention_cache.as_ref().map(|c| c.tables.clone()))
                .unwrap_or_default();
            self.mention_cache = Some(MentionCache {
                paths: answer.paths.clone(),
                more: answer.more,
                tables,
            });
            self.mention_stale = false;
        }
        let list = self.mention.as_mut()?;
        list.paths = answer.paths;
        list.more = answer.more;
        list.waiting = false;
        list.selected = 0;
        self.renarrow()
    }

    /// Moves the open list's selection, a negative count moving up, never past
    /// either end.
    pub(crate) fn move_mention(&mut self, steps: isize) {
        let rows = self.mention_rows().len();
        let Some(list) = &mut self.mention else {
            return;
        };
        if rows == 0 {
            list.selected = 0;
            return;
        }
        let moved = list.selected as isize + steps;
        list.selected = moved.clamp(0, rows as isize - 1) as usize;
    }

    /// Puts the selected name in the composer, replacing the token being typed,
    /// and closes the list. False when there is nothing to accept.
    pub(crate) fn accept_mention(&mut self) -> bool {
        let Some(path) = self.mention_chosen() else {
            return false;
        };
        if mentions::query(self.composer()).is_none() {
            return false;
        }
        self.composer = mentions::accepted(self.composer(), &path);
        self.close_mention();
        true
    }
}
