//! `sessionDetails.memory` and `_saya/memory/{add,forget}`: the choices in
//! `MEMORY.md` that apply to the session's folder, and the two ways a host
//! changes them.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use saya_store::{MemoryError, MemoryItem, MemoryScope};
use saya_types::PreferenceId;
use serde_json::{Value, json};

use super::details::{MAX_MEMORY_ITEMS, MAX_MEMORY_TEXT_CHARS};
use super::server::Server;
use super::wire::{self, INTERNAL_ERROR, INVALID_PARAMS};

/// The project root the folder's choices are kept under, if it has one.
fn project(cwd: &Path) -> Option<PathBuf> {
    crate::interactive::session_workspace::resolve_root(None, cwd)
        .ok()
        .flatten()
}

fn scope_name(scope: &MemoryScope) -> &'static str {
    match scope {
        MemoryScope::Everywhere => "everywhere",
        MemoryScope::Project(_) => "project",
    }
}

/// `_meta.saya.memory` of a `remember` call: the line it saved or already held.
pub(super) fn saved(added: &saya_store::Added) -> Value {
    let mut saved = row(&added.item);
    saved["added"] = json!(added.added);
    saved
}

fn row(item: &MemoryItem) -> Value {
    let text: String = item.text.chars().take(MAX_MEMORY_TEXT_CHARS).collect();
    json!({"id": item.id.as_str(), "text": text, "scope": scope_name(&item.scope)})
}

impl Server {
    /// Fills `memory` with the file and the items it holds for `cwd`, bounded.
    pub(super) async fn describe_memory(&self, memory: &mut Value, cwd: &Path) {
        let store = &self.settings.store;
        let root = project(cwd);
        let items = crate::memory::choices(store, root.as_deref()).await;
        let rows: Vec<Value> = items.iter().take(MAX_MEMORY_ITEMS).map(row).collect();
        memory["items"] = json!(rows);
        memory["file"] = json!(crate::memory::file(store).path().to_string_lossy());
    }

    /// `_saya/memory/add {sessionId, text, everywhere?}`.
    pub(super) fn add_memory(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let Some(text) = params.get("text").and_then(Value::as_str) else {
            return invalid("text is required");
        };
        let everywhere = match params.get("everywhere") {
            None => false,
            Some(Value::Bool(everywhere)) => *everywhere,
            Some(_) => return invalid("everywhere must be true or false"),
        };
        let (server, id, text) = (Rc::clone(self), id.clone(), text.to_owned());
        self.answering(id.clone(), None, async move |reply| {
            let store = &server.settings.store;
            let root = project(&session.cwd);
            let scope = match &root {
                _ if everywhere => Some(MemoryScope::Everywhere),
                Some(root) => {
                    crate::memory::adopt(store, root).await;
                    Some(crate::memory::project_scope(root))
                }
                None => None,
            };
            let frame = match scope {
                None => wire::error(
                    &id,
                    INVALID_PARAMS,
                    "there is no project folder here: pass everywhere",
                ),
                Some(scope) => {
                    let added =
                        crate::memory::off_thread(store, move |file| file.add(&scope, &text, None));
                    match added.await {
                        Ok(added) => wire::response(
                            &id,
                            json!({"added": added.added, "item": row(&added.item)}),
                        ),
                        Err(error) => failed(&id, &error),
                    }
                }
            };
            reply.send(frame).await;
        });
        None
    }

    /// `_saya/memory/forget {sessionId, id}`: withdraws one choice that applies
    /// to the folder, and says whether there was one.
    pub(super) fn forget_memory(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let Some(item) = params.get("id").and_then(Value::as_str) else {
            return Some(wire::error(id, INVALID_PARAMS, "id is required"));
        };
        let Ok(item) = PreferenceId::parse(item) else {
            return Some(wire::error(
                id,
                INVALID_PARAMS,
                "id is not a memory item id",
            ));
        };
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let store = &server.settings.store;
            let root = project(&session.cwd);
            let held = crate::memory::choices(store, root.as_deref())
                .await
                .iter()
                .any(|held| held.id == item);
            let forgotten = match held {
                true => crate::memory::off_thread(store, move |file| file.forget(&item)).await,
                false => Ok(false),
            };
            let frame = match forgotten {
                Ok(existed) => wire::response(&id, json!({"forgotten": existed})),
                Err(error) => failed(&id, &error),
            };
            reply.send(frame).await;
        });
        None
    }
}

fn failed(id: &Value, error: &MemoryError) -> String {
    let code = match error {
        MemoryError::TextNotAccepted | MemoryError::TooMany | MemoryError::TooMuchText => {
            INVALID_PARAMS
        }
        _ => INTERNAL_ERROR,
    };
    wire::error(id, code, &super::updates::one_line(&error.to_string()))
}
