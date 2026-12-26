//! Notes and remarks: numbered where the text names them, and written below
//! the paragraph that does.

use std::collections::HashMap;

/// What stands beside the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Beside {
    Note,
    EndNote,
    Remark,
}

impl Beside {
    fn word(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::EndNote => "end note",
            Self::Remark => "comment",
        }
    }
}

/// One note or remark, as its part holds it.
#[derive(Debug, Default)]
pub(super) struct Item {
    pub id: String,
    pub author: Option<String>,
    pub text: String,
}

#[derive(Debug, Default)]
pub(super) struct Marks {
    items: Vec<(Beside, Item, bool)>,
    at: HashMap<(Beside, String), usize>,
    counted: HashMap<Beside, usize>,
}

impl Marks {
    pub(super) fn add(&mut self, beside: Beside, items: Vec<Item>) {
        for item in items {
            self.at.insert((beside, item.id.clone()), self.items.len());
            self.items.push((beside, item, false));
        }
    }

    /// The mark for the text and what goes below its paragraph.
    pub(super) fn name(&mut self, beside: Beside, id: &str) -> Option<(String, String)> {
        let at = *self.at.get(&(beside, id.to_owned()))?;
        let (_, item, used) = self.items.get_mut(at)?;
        if *used || item.text.is_empty() {
            return None;
        }
        *used = true;
        let number = self.counted.entry(beside).or_default();
        *number += 1;
        let mark = format!("{} {number}", beside.word());
        Some((format!("[{mark}]"), told(&mark, item)))
    }

    /// What no place in the text names.
    pub(super) fn unused(&self) -> Vec<String> {
        let left = self.items.iter();
        left.filter(|(_, item, used)| !used && !item.text.is_empty())
            .map(|(beside, item, _)| told(&format!("{} without a place", beside.word()), item))
            .collect()
    }
}

fn told(mark: &str, item: &Item) -> String {
    match &item.author {
        Some(author) if !author.trim().is_empty() => {
            format!("[{mark}, {}: {}]", author.trim(), item.text)
        }
        _ => format!("[{mark}: {}]", item.text),
    }
}
