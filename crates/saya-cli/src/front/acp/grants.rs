//! `_saya/grants/list` and `_saya/grants/remove`: what the session may already
//! do without asking, as `/permissions` shows it: the session's own "allow for
//! this session" grants and the folder's saved "always allow" rules.
//!
//! Removing is the only change a host can make: a grant is narrowed, never
//! created or widened here. A rule is named by an id, `session:<token>` or
//! `folder:<prefix>`, exactly as the list gave it.

use std::rc::Rc;

use serde_json::{Value, json};

use super::server::Server;
use super::session::Session;
use super::updates::one_line;
use super::wire::{self, INTERNAL_ERROR, INVALID_PARAMS};
use saya_config::MAX_SAVED_RULES;

/// The most session grants one answer lists; the folder's rules add up to
/// [`MAX_SAVED_RULES`].
pub(super) const MAX_SESSION_GRANTS: usize = 128;
/// The longest rule text sent, in characters.
const MAX_RULE_CHARS: usize = 200;

const SESSION: &str = "session:";
const FOLDER: &str = "folder:";

/// Total entries a listing can hold: the figure advertised as `maxGrants`.
pub(super) const MAX_GRANTS: usize = MAX_SESSION_GRANTS + MAX_SAVED_RULES;

fn bounded(text: &str) -> String {
    one_line(text).chars().take(MAX_RULE_CHARS).collect()
}

impl Server {
    /// The folder's saved-rules store, where the engine reads it.
    fn saved_rules(&self, session: &Session) -> saya_config::SavedRulesStore {
        let state = self.settings.store.database_path();
        let dir = state.parent().unwrap_or(std::path::Path::new("."));
        crate::always_allow::store_in(dir, &session.cwd)
    }

    pub(super) fn list_grants(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let grants = session.grants();
        let mut listed: Vec<Value> = grants
            .tokens()
            .iter()
            .take(MAX_SESSION_GRANTS)
            .map(|token| {
                json!({
                    "id": format!("{SESSION}{token}"),
                    "scope": "session",
                    "rule": bounded(token),
                    "calls": grants.calls(token),
                })
            })
            .collect();
        let loaded = self.saved_rules(&session).load();
        listed.extend(loaded.rules.iter().map(|rule| {
            json!({
                "id": format!("{FOLDER}{}", rule.prefix),
                "scope": "folder",
                "rule": bounded(&rule.prefix),
                "savedAt": bounded(&rule.saved_at),
                "savedInSession": bounded(&rule.session),
            })
        }));
        let mut answer = json!({ "grants": listed });
        if !loaded.diagnostics.is_empty() {
            let notes: Vec<String> = loaded.diagnostics.iter().map(|d| bounded(d)).collect();
            answer["diagnostics"] = json!(notes);
        }
        Some(wire::response(id, answer))
    }

    pub(super) fn remove_grant(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let Some(named) = params.get("id").and_then(Value::as_str) else {
            return Some(wire::error(id, INVALID_PARAMS, "id is required"));
        };
        let answer = if let Some(token) = named.strip_prefix(SESSION) {
            json!({"removed": session.grants().revoke(token), "effective": "now"})
        } else if let Some(prefix) = named
            .strip_prefix(FOLDER)
            .filter(|prefix| saya_config::is_offerable_prefix(prefix))
        {
            match self.saved_rules(&session).forget(prefix) {
                Ok(removed) => json!({"removed": removed, "effective": "next sessions"}),
                Err(_) => {
                    return Some(wire::error(
                        id,
                        INTERNAL_ERROR,
                        "the saved rules could not be changed",
                    ));
                }
            }
        } else {
            return Some(wire::error(
                id,
                INVALID_PARAMS,
                "id is not a grant id: use an id from _saya/grants/list",
            ));
        };
        Some(wire::response(id, answer))
    }
}
