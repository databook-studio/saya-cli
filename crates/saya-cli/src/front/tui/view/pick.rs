//! The `/model` and `/provider` picker: what it is, not how it paints.

use crate::chat::pick::{DISPLAY_ENTRIES, MAX_ENTRIES, PickEntry, PickKind, PickList};
use crate::front::tui::theme::Charset;
use crate::slash::SlashCommand;

/// The longest filter the pane keeps, in characters.
pub(crate) const QUERY_MAX: usize = 64;

/// The picker over one list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PickPane {
    pub(crate) list: PickList,
    pub(crate) query: String,
    pub(crate) selected: usize,
    pub(crate) charset: Charset,
}

impl PickPane {
    /// The pane over `list`, on the entry in force. A list longer than the cap
    /// is cut to it: the pane never holds more than a list may.
    pub(crate) fn new(mut list: PickList) -> Self {
        list.entries.truncate(MAX_ENTRIES);
        let selected = list.entries.iter().position(|entry| entry.current);
        Self {
            list,
            query: String::new(),
            selected: selected.unwrap_or(0),
            charset: Charset::Utf8,
        }
    }

    /// The filter text, as typing left it.
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// The selected row's index into [`PickPane::visible`].
    pub(crate) fn selected(&self) -> usize {
        self.selected
    }

    /// Which command the pane belongs to.
    pub(crate) fn kind(&self) -> PickKind {
        self.list.kind
    }

    /// The entries the filter leaves: those whose value holds the filter,
    /// compared without case. Every entry held is searched; at most
    /// [`DISPLAY_ENTRIES`] are shown.
    pub(crate) fn visible(&self) -> Vec<&PickEntry> {
        let needle = self.query.trim().to_lowercase();
        self.list
            .entries
            .iter()
            .filter(|entry| entry.value.to_lowercase().contains(&needle))
            .take(DISPLAY_ENTRIES)
            .collect()
    }

    /// Moves the selection one row up, and no further than the first.
    pub(crate) fn up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    /// Moves the selection one row down, and no further than the last.
    pub(crate) fn down(&mut self) {
        let last = self.visible().len().saturating_sub(1);
        self.selected = (self.selected + 1).min(last);
    }

    /// Adds one character to the filter, up to [`QUERY_MAX`]; the list starts
    /// again from its top.
    pub(crate) fn type_char(&mut self, character: char) {
        if character.is_control() || self.query.chars().count() >= QUERY_MAX {
            return;
        }
        self.query.push(character);
        self.selected = 0;
    }

    /// Takes the filter's last character back.
    pub(crate) fn backspace(&mut self) {
        if self.query.pop().is_some() {
            self.selected = 0;
        }
    }

    /// The typed command the selection stands for. A model filter that matches
    /// nothing stands for the name typed: a gateway serves names no list holds.
    pub(crate) fn chosen(&self) -> Option<SlashCommand> {
        let visible = self.visible();
        match visible.get(self.selected) {
            Some(entry) => Some(self.kind().command(&entry.value)),
            None if self.kind() == PickKind::Model && !self.query.trim().is_empty() => {
                Some(self.kind().command(self.query.trim()))
            }
            None => None,
        }
    }
}
