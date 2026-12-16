//! The `profile` config option: the configured profiles (`[[ai.endpoints]]`)
//! this session can serve a phase from, with the one serving the active phase
//! current. Choosing one is the per-chat phase override
//! (`_saya/session/setPhaseModel` for the active phase): one operation.

use serde_json::{Value, json};

use super::super::session::Session;
use crate::interactive::session::phase::{self, Phase};

/// The value that goes back to the phase's configured role.
const ROLE: &str = "default";

/// The declared profiles whose key is available, in name order.
fn usable(session: &Session) -> Vec<String> {
    let resolved = &session.runtime.resolved;
    let resolver = session.runtime.secret_resolver();
    resolved
        .endpoints
        .iter()
        .filter(|(name, _)| name.as_str() != saya_config::ORCHESTRATOR_ROLE)
        .filter(|(_, endpoint)| phase::unusable(resolved, &resolver, endpoint).is_none())
        .map(|(name, _)| name.clone())
        .collect()
}

/// The profile serving the active phase, when it is a declared one.
fn current(session: &Session) -> Option<String> {
    let record = session.record.borrow();
    let view = phase::view(&record.state, &session.runtime.resolved);
    match view.active {
        Phase::Plan => view.plan.profile,
        Phase::Build => view.build.profile,
    }
}

/// The option, or `None` when the session has no usable profile.
pub(super) fn option(session: &Session) -> Option<Value> {
    let names = usable(session);
    if names.is_empty() {
        return None;
    }
    let current = current(session).filter(|name| names.contains(name));
    let mut rows: Vec<Value> = names
        .iter()
        .map(|name| json!({"value": name, "name": name}))
        .collect();
    let reset = !names.iter().any(|name| name == ROLE);
    if reset {
        rows.insert(0, json!({"value": ROLE, "name": "Default"}));
    }
    let shown = current.unwrap_or_else(|| ROLE.to_owned());
    Some(
        json!({"id": "profile", "name": "Profile", "category": "model",
        "type": "select", "currentValue": shown, "options": rows}),
    )
}

impl Session {
    /// States a profile on the active phase, from the usable ones only.
    pub(super) async fn set_profile(&self, value: &str) -> Result<(), String> {
        let phase = self.record.borrow().state.phase.active.as_str();
        let names = usable(self);
        let profile = if value == ROLE && !names.iter().any(|name| name == ROLE) {
            None
        } else if names.iter().any(|name| name == value) {
            Some(value)
        } else {
            return Err(format!("profile `{value}` is not one this session can use"));
        };
        self.choose_phase_model(phase, profile)
            .await
            .map_err(|(_, words)| words)
    }
}
