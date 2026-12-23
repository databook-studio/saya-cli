//! `_saya/instructions/get` and `set`: the personal `instructions.md` in the
//! user's config folder (`config::personal_instructions`). Instructions are
//! read for every turn, so a change applies from the next one.

use std::rc::Rc;
use std::sync::Arc;

use saya_config::{DEFAULT_PERSONAL_INSTRUCTION_BYTES, personal_instructions_path};
use serde_json::{Value, json};

use super::server::Server;
use super::wire::{self, INTERNAL_ERROR, INVALID_PARAMS};
use crate::config::personal_instructions as file;

/// The most the text may ever be: what `initialize` states.
pub(super) const MAX_BYTES: usize = DEFAULT_PERSONAL_INSTRUCTION_BYTES;

impl Server {
    pub(super) fn get_instructions(self: &Rc<Self>, id: &Value) -> Option<String> {
        self.instructions(id, None)
    }

    pub(super) fn set_instructions(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let field = |name: &str| params.get(name).and_then(Value::as_str).map(str::to_owned);
        let (Some(text), Some(digest)) = (field("text"), field("expectedDigest")) else {
            let message = "text and expectedDigest are required";
            return Some(wire::error(id, INVALID_PARAMS, message));
        };
        self.instructions(id, Some((text, digest)))
    }

    /// Reads the file, or replaces it first: the answer states it either way.
    fn instructions(
        self: &Rc<Self>,
        id: &Value,
        change: Option<(String, String)>,
    ) -> Option<String> {
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let loader = Arc::clone(&server.settings.runtime);
            let home = server.settings.config_home.clone();
            let done = tokio::task::spawn_blocking(move || {
                // The user's own limits: the config home holds no project layer.
                let settings = loader(&home)
                    .map(|runtime| runtime.resolved.instructions)
                    .map_err(|_| (INTERNAL_ERROR, "the configuration did not load".to_owned()))?;
                let max = settings.personal_max_bytes.min(settings.total_max_bytes);
                let current = match change {
                    Some((text, digest)) => file::write(&home, &text, &digest, max),
                    None => file::read(&home),
                }
                .map_err(|message| (INVALID_PARAMS, message))?;
                Ok::<_, (i64, String)>(json!({
                    "file": personal_instructions_path(&home).to_string_lossy(),
                    "text": current.text,
                    "digest": current.digest,
                    "maxBytes": max,
                    "enabled": settings.personal_enabled,
                }))
            });
            let frame = match done.await {
                Ok(Ok(answer)) => wire::response(&id, answer),
                Ok(Err((code, message))) => wire::error(&id, code, &message),
                Err(_) => wire::error(&id, INTERNAL_ERROR, "the request did not finish"),
            };
            reply.send(frame).await;
        });
        None
    }
}
