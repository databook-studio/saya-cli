//! Loading a child session: its record is replayed to the host and the session
//! is held open for reading only, with no run behind it.

use std::rc::Rc;

use saya_harness::session_lifecycle::ensure_not_deleted;
use saya_store::{FsSessionStore, RedactedSession, SessionStore};
use serde_json::{Value, json};

use super::server::Server;
use super::updates::{frame, one_line};
use super::wire::{self, INTERNAL_ERROR};
use super::{children, messages, modes};

/// The most bytes of one side of a replayed turn.
const REPLAY_BYTES: usize = 8 * 1024;

fn bound(text: &str) -> &str {
    let mut end = text.len().min(REPLAY_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

impl Server {
    /// The record `session/load` names, when it is a child's. `None` is any
    /// other session, which the ordinary load opens.
    pub(super) async fn child_record(&self, name: &str) -> Option<(RedactedSession, String)> {
        let store = FsSessionStore::new(&self.settings.session_dir);
        let record = store.load(name).await.ok().flatten()?;
        let parent = children::parent_of(&record)?.to_owned();
        Some((record, parent))
    }

    /// Answers `session/load` for a child: its one turn replayed, and the
    /// answer says it is read-only and whose it is.
    pub(super) async fn open_child(
        self: &Rc<Self>,
        id: &Value,
        name: &str,
        (record, parent): (RedactedSession, String),
    ) {
        let store = FsSessionStore::new(&self.settings.session_dir);
        if let Err(error) = ensure_not_deleted(&store, name) {
            let words = one_line(&format!("the session cannot be opened: {error}"));
            self.out.send(wire::error(id, INTERNAL_ERROR, &words)).await;
            return;
        }
        self.children
            .borrow_mut()
            .insert(name.to_owned(), parent.clone());
        for (index, turn) in record.turns.iter().enumerate() {
            for (tag, text) in [
                ("user_message_chunk", &turn.user),
                ("agent_message_chunk", &turn.assistant),
            ] {
                if text.is_empty() {
                    continue;
                }
                let update = json!({
                    "sessionUpdate": tag,
                    "content": {"type": "text", "text": bound(text)},
                    "_meta": messages::meta(index + 1),
                });
                self.out.send(frame(name, update)).await;
            }
        }
        let mut saya = children::meta(&record, &parent, self.runs_helper(name));
        saya["readOnly"] = json!(true);
        let result = json!({
            "modes": modes::state(modes::READ_ONLY, false),
            "_meta": {"saya": saya},
        });
        self.out.send(wire::response(id, result)).await;
    }
}
