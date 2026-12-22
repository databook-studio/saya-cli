//! `_saya/sessionDetails`: what the engine knows about one open session, for a
//! host's popover and skills list. Only what is known is stated; a figure that
//! is a guess carries `estimated: true`, and every list is bounded.

use std::rc::Rc;

use serde_json::{Value, json};

use super::server::Server;
use super::session::Session;
use super::updates::one_line;
use super::wire::{self, INTERNAL_ERROR, INVALID_PARAMS};
use crate::agent::context::sources::{MAX_INSTRUCTION_REQUEST_BYTES, project_instructions};
use saya_store::ProjectPreferenceStore;

/// The most instruction files, skills and description characters one answer carries.
pub(super) const MAX_INSTRUCTION_FILES: usize = 64;
pub(super) const MAX_SKILLS: usize = 256;
pub(super) const MAX_DESCRIPTION_CHARS: usize = 200;
/// The most memory items one answer lists, and the characters of each text.
pub(super) const MAX_MEMORY_ITEMS: usize = 50;
pub(super) const MAX_MEMORY_TEXT_CHARS: usize = 200;

/// A rough token count of `bytes` of text: four bytes to a token.
fn estimate(bytes: usize) -> u64 {
    (bytes as u64).div_ceil(4)
}

impl Server {
    /// The answer to `_saya/sessionDetails {sessionId}`: read from a task,
    /// since the memory items come from the state store.
    pub(super) fn session_details(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let mut answer = details(&session, &server.settings.config_home);
            answer["mcpServers"] = json!(super::mcp::servers(&session));
            let hooks = super::hooks::listed(&session.runtime.resolved.hooks);
            if !hooks.is_empty() {
                answer["hooks"] = json!(hooks);
            }
            let items = memory_items(&server.settings.store, &session.cwd).await;
            answer["memory"]["items"] = json!(items);
            server.out.send(wire::response(&id, answer)).await;
        });
        None
    }

    /// `_saya/memory/forget {sessionId, id}`: withdraws one project preference
    /// the folder holds, and says whether there was one.
    pub(super) fn forget_memory(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let Some(item) = params.get("id").and_then(Value::as_str) else {
            return Some(wire::error(id, INVALID_PARAMS, "id is required"));
        };
        if saya_types::PreferenceId::parse(item).is_err() {
            return Some(wire::error(
                id,
                INVALID_PARAMS,
                "id is not a memory item id",
            ));
        }
        let (server, id, item) = (Rc::clone(self), id.clone(), item.to_owned());
        self.tasks.borrow_mut().spawn_local(async move {
            let frame = match worktree(&session.cwd) {
                Some(worktree) => match server
                    .settings
                    .store
                    .forget_project_preference(&worktree, &item_id(&item))
                    .await
                {
                    Ok(existed) => wire::response(&id, json!({"forgotten": existed})),
                    Err(_) => wire::error(&id, INTERNAL_ERROR, "the memory could not be changed"),
                },
                None => wire::response(&id, json!({"forgotten": false})),
            };
            server.out.send(frame).await;
        });
        None
    }
}

fn item_id(text: &str) -> saya_types::PreferenceId {
    saya_types::PreferenceId::parse(text).expect("the id was checked")
}

/// The worktree the folder's project preferences are scoped to.
fn worktree(cwd: &std::path::Path) -> Option<saya_types::WorktreeId> {
    let root = crate::interactive::session_workspace::resolve_root(None, cwd)
        .ok()
        .flatten()?;
    crate::commands::preferences::worktree_id_for(&root).ok()
}

/// The folder's project preferences, bounded: what a host lists as memory.
async fn memory_items(store: &saya_store::SqliteStateStore, cwd: &std::path::Path) -> Vec<Value> {
    let Some(worktree) = worktree(cwd) else {
        return Vec::new();
    };
    let listed = store
        .list_project_preferences(&worktree)
        .await
        .unwrap_or_default();
    listed
        .iter()
        .take(MAX_MEMORY_ITEMS)
        .map(|item| {
            let line = one_line(&item.text);
            let text: String = line.chars().take(MAX_MEMORY_TEXT_CHARS).collect();
            json!({"id": item.id.as_str(), "text": text})
        })
        .collect()
}

fn details(session: &Rc<Session>, config_home: &std::path::Path) -> Value {
    let runtime = &session.runtime;
    let projection = project_instructions(
        &runtime.resolved.instructions,
        Some(&session.cwd),
        Some(&session.cwd),
        config_home,
        MAX_INSTRUCTION_REQUEST_BYTES,
    );
    let files: Vec<Value> = projection
        .sources
        .iter()
        .take(MAX_INSTRUCTION_FILES)
        .map(|source| json!({"path": source.path, "bytes": source.file_size}))
        .collect();
    let (skills, skill_bytes, messages_bytes, model) = {
        let record = session.record.borrow();
        let state = &record.state;
        let skills: Vec<&crate::plugins::skills::Skill> = state.skills.iter().collect();
        let skill_bytes: usize = skills
            .iter()
            .map(|skill| skill.name.len() + skill.description.len())
            .sum();
        let messages: usize = state
            .turns
            .iter()
            .map(|turn| turn.user.len() + turn.assistant.len())
            .sum();
        let listed: Vec<Value> = skills
            .iter()
            .take(MAX_SKILLS)
            .map(|skill| {
                let line = one_line(&skill.description);
                let description: String = line.chars().take(MAX_DESCRIPTION_CHARS).collect();
                json!({"name": skill.name, "description": description})
            })
            .collect();
        (listed, skill_bytes, messages, state.model.clone())
    };
    let instruction_bytes: usize = projection.sources.iter().map(|s| s.included_bytes).sum();
    let context = crate::chat::window_tokens(runtime, &model).map(|window| {
        let mut context = json!({"windowTokens": window});
        if let Some(used) = session.front.measured_input() {
            context["usedTokens"] = json!(used);
        }
        let parts: Vec<Value> = [
            ("instructions", instruction_bytes),
            ("skills", skill_bytes),
            ("messages", messages_bytes),
        ]
        .into_iter()
        .filter(|(_, bytes)| *bytes > 0)
        .map(|(kind, bytes)| json!({"kind": kind, "tokens": estimate(bytes), "estimated": true}))
        .collect();
        context["parts"] = json!(parts);
        context
    });
    let mode = runtime.resolved.memory.mode;
    json!({
        "instructionFiles": files,
        "skills": skills,
        "context": context,
        "memory": {"enabled": mode != saya_config::MemoryMode::Off, "mode": mode.as_str()},
    })
}
