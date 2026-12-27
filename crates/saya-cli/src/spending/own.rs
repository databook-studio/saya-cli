//! What this process wrote into the record, kept to make the record again when
//! its file is deleted under the program.

use std::collections::HashMap;
use std::path::Path;

use saya_store::{SpendingBasis, SpendingEntry};

/// The rows that are kept; what is beyond them is in the file only.
const MAX_ROWS: usize = 10_000;

type Key = (String, String, &'static str, String, String, SpendingBasis);

/// This process's own calls, added up as the record adds them up.
#[derive(Default)]
pub(super) struct Own(HashMap<Key, (SpendingEntry, u64)>);

fn key(entry: &SpendingEntry) -> Key {
    (
        entry.day.as_str().to_owned(),
        entry.chat.clone(),
        entry.call,
        entry.provider.clone(),
        entry.model.clone(),
        entry.basis,
    )
}

impl Own {
    pub(super) fn note(&mut self, entry: &SpendingEntry) {
        self.join(entry.clone(), 1);
    }

    fn join(&mut self, entry: SpendingEntry, calls: u64) {
        let key = key(&entry);
        if let Some((held, count)) = self.0.get_mut(&key) {
            held.micros = held.micros.saturating_add(entry.micros);
            held.input_tokens = held.input_tokens.saturating_add(entry.input_tokens);
            held.output_tokens = held.output_tokens.saturating_add(entry.output_tokens);
            *count = count.saturating_add(calls);
        } else if self.0.len() < MAX_ROWS {
            self.0.insert(key, (entry, calls));
        }
    }

    /// Takes deleted chats out; what they cost stays, under no name.
    pub(super) fn forget(&mut self, chats: &[String]) {
        let (gone, kept) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|(_, (entry, _))| chats.contains(&entry.chat));
        self.0 = kept;
        let gone: HashMap<Key, (SpendingEntry, u64)> = gone;
        for (mut entry, calls) in gone.into_values() {
            entry.chat.clear();
            self.join(entry, calls);
        }
    }

    pub(super) fn rows(&self) -> impl Iterator<Item = (&SpendingEntry, u64)> {
        self.0.values().map(|(entry, calls)| (entry, *calls))
    }
}

/// Which file is at `path`, to tell that the one that is open is no longer it.
/// Where the system does not say, only that there is one.
pub(super) fn file_at(path: &Path) -> Option<(u64, u64)> {
    let found = std::fs::metadata(path).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        Some((found.dev(), found.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = found;
        Some((0, 0))
    }
}
