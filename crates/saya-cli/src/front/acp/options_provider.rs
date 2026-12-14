//! The `provider` config option: the providers a session may switch to, and
//! the switch, which is the session command layer's own `/provider` (never
//! written to the configuration). The model option is then re-emitted for
//! the new provider by the caller.

use serde_json::{Value, json};

use super::super::session::Session;
use super::super::setup_status::display_name;
use crate::interactive::session::commands::SessionAction;
use crate::slash::SlashCommand;

/// The provider in force: the session's preset, else its protocol.
fn current(session: &Session) -> String {
    let record = session.record.borrow();
    let state = &record.state;
    state
        .provider_preset
        .clone()
        .unwrap_or_else(|| state.provider.clone())
}

/// What the session may switch to, in a stable order (the provider it opened
/// on first); the one in force is always among them. A cloud route counts
/// only when the session's configuration is complete for it.
fn choices(session: &Session) -> Vec<String> {
    let mut ids: Vec<String> = session.offered.clone();
    let record = session.record.borrow();
    let routes = record
        .state
        .ready_routes
        .iter()
        .map(|ready| ready.route.name());
    for id in routes.chain([current(session).as_str()]) {
        if !ids.iter().any(|seen| seen == id) {
            ids.push(id.to_owned());
        }
    }
    ids
}

/// The option, or `None` when the session has nothing to switch to: only the
/// provider it opened on is connected.
pub(super) fn option(session: &Session) -> Option<Value> {
    let ids = choices(session);
    if session.offered.len() < 2 && ids.len() < 2 {
        return None;
    }
    let rows: Vec<Value> = ids
        .iter()
        .map(|id| json!({"value": id, "name": display_name(id)}))
        .collect();
    Some(
        json!({"id": "provider", "name": "Provider", "category": "model", "type": "select",
        "currentValue": current(session), "options": rows}),
    )
}

impl Session {
    /// States a provider on the session, from the offered ones only, and the
    /// run is restated on it. A model the new provider does not list is
    /// replaced by that provider's default.
    pub(super) async fn set_provider(&self, value: &str) -> Result<(), String> {
        if !choices(self).iter().any(|id| id == value) {
            return Err(format!(
                "provider `{value}` is not one this session can use; its key is not connected."
            ));
        }
        let (before, was) = (self.record.borrow().state.prompt_overrides(), current(self));
        let said = self
            .record
            .borrow_mut()
            .state
            .apply(SlashCommand::Provider(Some(value.to_owned())), &[]);
        match said {
            SessionAction::Message(_) => {}
            SessionAction::Error(words) => return Err(words),
            other => return Err(format!("the provider could not be stated ({other:?})")),
        }
        if current(self) != was {
            self.keep_a_model_of_the_provider();
        }
        let after = self.record.borrow().state.prompt_overrides();
        if after != before {
            self.restate(after).await?;
        }
        let model = self.record.borrow().state.model.clone();
        self.front
            .set_window(crate::chat::window_tokens(&self.runtime, &model));
        Ok(())
    }

    /// A protocol name keeps the model it had: one the new provider does not
    /// list gives way to its default.
    fn keep_a_model_of_the_provider(&self) {
        let mut record = self.record.borrow_mut();
        let source = crate::interactive::session::commands::pick_apply::model_source(&record.state);
        let listed = saya_config::models_for(source.protocol, source.preset)
            .iter()
            .any(|info| info.id == record.state.model);
        if !listed {
            record.state.model = source.preset.and_then(saya_config::preset).map_or_else(
                || saya_config::default_model(source.protocol).to_owned(),
                |row| row.model.to_owned(),
            );
        }
    }
}
