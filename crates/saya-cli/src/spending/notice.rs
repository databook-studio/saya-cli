//! What there is to say about spending while it happens, and to whom.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use super::judge::Against;
use super::settings::SettingsProblem;

/// Why the record is not whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trouble {
    /// A call could not be written down; it counts while the program runs.
    Unsaved,
    /// What was spent before cannot be read.
    Unread,
    /// The record is a newer SAYA's.
    Newer,
    /// Its file was deleted while the program ran, and is made again.
    Remade,
}

impl Trouble {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Unsaved => "unsaved",
            Self::Unread => "unread",
            Self::Newer => "newer",
            Self::Remade => "remade",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SpendingNotice {
    /// A limit is 80 % used.
    Near(Against),
    /// A limit cannot count a call to this model: its price is not known, or
    /// the provider did not say what the call used.
    Unpriced {
        provider: String,
        model: String,
        reported: bool,
    },
    Trouble(Trouble),
    Settings(SettingsProblem),
}

/// Says a notice on the surface that shows one chat.
pub(crate) type Voice = Arc<dyn Fn(&SpendingNotice) + Send + Sync>;

/// The voices of the open chats, and what each has been told already.
#[derive(Default)]
pub(super) struct Voices {
    by_chat: Mutex<HashMap<String, Voice>>,
    said: Mutex<HashSet<String>>,
}

impl Voices {
    pub(super) fn set(&self, chat: &str, voice: Voice) {
        let mut voices = self.by_chat.lock().unwrap_or_else(PoisonError::into_inner);
        voices.insert(chat.to_owned(), voice);
    }

    pub(super) fn forget(&self, chats: &[String]) {
        let mut voices = self.by_chat.lock().unwrap_or_else(PoisonError::into_inner);
        voices.retain(|chat, _| !chats.contains(chat));
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        said.retain(|key| {
            let chat = key.split('\n').next().unwrap_or_default();
            chat.is_empty() || !chats.iter().any(|gone| gone == chat)
        });
    }

    /// Says `notice` to `chat` once for each `occasion`. A call nobody shows
    /// (a headless run, a job of its own) has it on stderr.
    pub(super) fn say(&self, chat: Option<&str>, occasion: &str, notice: &SpendingNotice) {
        let key = format!("{}\n{occasion}", chat.unwrap_or_default());
        let first = {
            let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
            said.insert(key)
        };
        if !first {
            return;
        }
        let voice = chat.and_then(|chat| {
            let voices = self.by_chat.lock().unwrap_or_else(PoisonError::into_inner);
            voices.get(chat).cloned()
        });
        match voice {
            Some(voice) => voice(notice),
            None => eprintln!("warning: {}", super::words::notice(notice)),
        }
    }
}
