//! What a run's checkpoints know about the conversation: the first message it
//! answered, the run that answered before it, and which messages ran a command.

use super::{MAX_REWIND_RECORD_BYTES, RewindStore};
use crate::commands::coding::{CodingError, context, host};
use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;
const NAME: &str = "conversation.json";

/// The most messages with a command this note holds; the oldest are dropped.
const MAX_COMMAND_TURNS: usize = 256;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Conversation {
    version: u32,
    /// The first message this run answered, when it had edited nothing yet.
    pub(super) since: Option<u32>,
    /// The job that answered the messages before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) previous: Option<String>,
    pub(super) commands: Vec<u32>,
    /// Messages whose end state was not captured: from one, up to the next
    /// that was, or open while none has been.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) unknown: Vec<(u32, Option<u32>)>,
}

impl Conversation {
    pub(super) fn is_unknown_at(&self, message: u32) -> bool {
        self.unknown
            .iter()
            .any(|(from, until)| *from <= message && until.is_none_or(|until| message < until))
    }
}

impl RewindStore {
    pub(super) fn conversation(&self) -> Conversation {
        context::read(&self.root().join(NAME), MAX_REWIND_RECORD_BYTES)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Conversation>(&bytes).ok())
            .filter(|note| note.version == VERSION)
            .unwrap_or_default()
    }

    /// States where this run joined the conversation; only the first statement
    /// counts, and only while nothing has been edited.
    pub(super) fn begin_conversation(
        &self,
        since: u32,
        previous: Option<String>,
        untouched: bool,
    ) -> Result<(), CodingError> {
        if !untouched || self.root().join(NAME).is_file() || !self.turns()?.is_empty() {
            return Ok(());
        }
        self.write_conversation(Conversation {
            since: Some(since),
            previous,
            ..Conversation::default()
        })
    }

    pub(super) fn note_command(&self, turn: u32) -> Result<(), CodingError> {
        let mut note = self.conversation();
        if note.commands.contains(&turn) {
            return Ok(());
        }
        note.commands.push(turn);
        let excess = note.commands.len().saturating_sub(MAX_COMMAND_TURNS);
        note.commands.drain(..excess);
        self.write_conversation(note)
    }

    /// A checkpoint of message `turn` could not be taken.
    pub(super) fn note_missed(&self, turn: u32) -> Result<(), CodingError> {
        let mut note = self.conversation();
        if note.unknown.iter().any(|(_, until)| until.is_none()) {
            return Ok(());
        }
        note.unknown.push((turn, None));
        let excess = note.unknown.len().saturating_sub(MAX_COMMAND_TURNS);
        note.unknown.drain(..excess);
        self.write_conversation(note)
    }

    /// The state is known again as of message `turn`.
    pub(super) fn note_captured(&self, turn: u32) -> Result<(), CodingError> {
        let mut note = self.conversation();
        if note.unknown.iter().all(|(_, until)| until.is_some()) {
            return Ok(());
        }
        note.unknown
            .retain(|(from, until)| until.is_some() || *from < turn);
        for (_, until) in &mut note.unknown {
            until.get_or_insert(turn);
        }
        self.write_conversation(note)
    }

    fn write_conversation(&self, mut note: Conversation) -> Result<(), CodingError> {
        note.version = VERSION;
        let bytes = serde_json::to_vec(&note).map_err(CodingError::owner)?;
        let path = host::private_directory(self.root())?.join(NAME);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(CodingError::owner(error)),
        }
        context::write_new(&path, &bytes, MAX_REWIND_RECORD_BYTES)
    }
}
