//! Session configuration options: the mode and the model, as the schema's
//! `select` options, and the one operation that changes the model.
//!
//! Only what maps onto an existing Saya setting safely is offered. The mode
//! has the values `session/set_mode` offers and its rules (`bypass` only with
//! the user's `allow_bypass_in_editors`, never wider than the session allows). The model is chosen from
//! the catalogue for the session's provider, the list the other fronts print
//! for a bare `/model`; a name outside it is refused, so an editor cannot
//! point a session at a model the configuration does not offer.

use std::rc::Rc;

use serde_json::{Value, json};

use super::modes;
use super::server::Server;
use super::session::Session;
use super::wire::{self, BUSY, INVALID_PARAMS};
use crate::chat::pick::{Listing, models};
use crate::interactive::session::commands::{SessionAction, pick_apply};
use crate::slash::SlashCommand;

#[path = "options_live.rs"]
mod live;
#[path = "options_profile.rs"]
mod profile;
#[path = "options_provider.rs"]
mod provider;

#[cfg(test)]
#[path = "options_live_tests.rs"]
mod live_tests;

/// The most models one option lists. A name beyond it that is in the
/// catalogue is still accepted: the list is what an editor shows.
const OFFERED_MODELS: usize = 100;

/// The catalogue's model names for the session's provider, in its order.
fn catalogue(session: &Session) -> Vec<String> {
    let record = session.record.borrow();
    let list = models(
        &pick_apply::model_source(&record.state),
        Listing::Unsupported,
    );
    list.entries.into_iter().map(|entry| entry.value).collect()
}

/// The efforts a session may choose, in the order they are offered. `minimal`
/// is not a setting (see `saya_config::ReasoningEffort`).
const EFFORTS: [saya_config::ReasoningEffort; 4] = [
    saya_config::ReasoningEffort::Adaptive,
    saya_config::ReasoningEffort::Low,
    saya_config::ReasoningEffort::Medium,
    saya_config::ReasoningEffort::High,
];

fn effort_named(name: &str) -> Option<saya_config::ReasoningEffort> {
    EFFORTS.into_iter().find(|effort| effort.as_str() == name)
}

/// Whether the catalogue, or the provider's own listing, says the model
/// exposes a reasoning-effort control.
fn supports_effort(session: &Session, model: &str) -> bool {
    saya_config::model_info(model).is_some_and(|info| info.reasoning_effort == Some(true))
        || session.live_reasoning(model) == Some(true)
}

/// The model names the session offers, the current one first when the list is
/// live: the provider's listing, else the catalogue.
fn offered(session: &Session) -> Vec<String> {
    let current = session.record.borrow().state.model.clone();
    let live = session.live_rows();
    let mut names: Vec<String>;
    if live.is_empty() {
        names = catalogue(session);
        names.truncate(OFFERED_MODELS);
        if !names.contains(&current) {
            names.insert(0, current);
        }
    } else {
        names = live
            .into_iter()
            .map(|row| row.id)
            .filter(|id| *id != current)
            .collect();
        names.insert(0, current);
        names.truncate(OFFERED_MODELS);
    }
    names
}

/// The effort in force: the session's own choice, else the configured one.
fn current_effort(session: &Session) -> &'static str {
    session
        .record
        .borrow()
        .state
        .reasoning_effort
        .or(session.runtime.resolved.ai.reasoning_effort)
        .unwrap_or(saya_config::ReasoningEffort::Adaptive)
        .as_str()
}

/// Every option the session offers, with the value in force.
pub(super) fn config_options(session: &Session) -> Value {
    let current = session.record.borrow().state.model.clone();
    let live = session.live_rows();
    let model: Vec<Value> = offered(session)
        .iter()
        .map(|name| {
            if live.is_empty() {
                json!({"value": name, "name": name})
            } else {
                live::row(name, live.iter().find(|row| row.id == *name))
            }
        })
        .collect();
    let mode: Vec<Value> = modes::state(session.mode_id(), session.allow_bypass)["availableModes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| json!({"value": row["id"], "name": row["name"]}))
        .collect();
    let mut options = vec![
        json!({"id": "mode", "name": "Mode", "category": "mode", "type": "select",
         "currentValue": session.mode_id(), "options": mode}),
        json!({"id": "model", "name": "Model", "category": "model", "type": "select",
         "currentValue": current, "options": model}),
    ];
    if let Some(provider) = provider::option(session) {
        options.push(provider);
    }
    if let Some(profile) = profile::option(session) {
        options.push(profile);
    }
    if supports_effort(session, &current) {
        let efforts: Vec<Value> = EFFORTS
            .iter()
            .map(|effort| json!({"value": effort.as_str(), "name": effort.as_str()}))
            .collect();
        options.push(
            json!({"id": "effort", "name": "Effort", "category": "thought_level",
            "type": "select", "currentValue": current_effort(session), "options": efforts}),
        );
    }
    Value::Array(options)
}

impl Session {
    /// States a model on the session: the catalogue's names only, through the
    /// session-command layer's own `/model`, and the run is restated on it
    /// exactly as the line front restates its run. The words said, or why not.
    pub(super) async fn set_model(&self, value: &str) -> Result<String, String> {
        if !offered(self).iter().any(|name| name == value) {
            return Err(format!(
                "model `{value}` is not in this provider's list; /model lists it."
            ));
        }
        let before = self.record.borrow().state.prompt_overrides();
        let words = match self
            .record
            .borrow_mut()
            .state
            .apply(SlashCommand::Model(Some(value.to_owned())), &[])
        {
            SessionAction::Message(words) => words,
            SessionAction::Error(words) => return Err(words),
            other => return Err(format!("the model could not be stated ({other:?})")),
        };
        let after = self.record.borrow().state.prompt_overrides();
        if after != before {
            self.restate(after).await?;
        }
        self.front
            .set_window(crate::chat::window_tokens(&self.runtime, value));
        Ok(words)
    }
}

impl Session {
    /// States a reasoning effort on the session: only for a model that exposes
    /// the control, and the run is restated on it like a model change.
    pub(super) async fn set_effort(&self, value: &str) -> Result<(), String> {
        let model = self.record.borrow().state.model.clone();
        if !supports_effort(self, &model) {
            return Err(format!(
                "config option `effort` is not offered for model `{model}`"
            ));
        }
        let effort = effort_named(value).ok_or_else(|| {
            format!("effort `{value}` is not offered: adaptive, low, medium or high")
        })?;
        self.record.borrow_mut().state.reasoning_effort = Some(effort);
        let overrides = self.record.borrow().state.prompt_overrides();
        self.restate(overrides).await
    }
}

impl Server {
    /// `session/set_config_option`: the mode or the model, and nothing else.
    pub(super) fn set_config_option(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let invalid = |message: String| Some(wire::error(id, INVALID_PARAMS, &message));
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let Some(option) = params.get("configId").and_then(Value::as_str) else {
            return invalid("configId is required".to_owned());
        };
        if !matches!(option, "mode" | "model" | "effort" | "provider" | "profile") {
            let shown: String = option.chars().take(64).collect();
            return invalid(format!("config option `{shown}` is not supported"));
        }
        let value = match (
            params.get("type").and_then(Value::as_str),
            params.get("value"),
        ) {
            (None | Some("select"), Some(Value::String(value))) => value.clone(),
            _ => return invalid(format!("config option `{option}` takes a value id")),
        };
        if option == "mode" {
            let current = match session.set_mode(&value) {
                Ok(current) => current,
                Err(message) => return invalid(message),
            };
            let held = session.hold_for_phase();
            let (server, id) = (Rc::clone(self), id.clone());
            self.tasks.borrow_mut().spawn_local(async move {
                if held {
                    session.settle_phase().await;
                    session.busy.set(false);
                }
                let options = config_options(&session);
                server.out.send(wire::response(&id, json!({"configOptions": options}))).await;
                let mode = json!({"sessionUpdate": "current_mode_update", "currentModeId": current});
                session.chunks().send(mode).await;
                let update = json!({"sessionUpdate": "config_option_update", "configOptions": config_options(&session)});
                session.chunks().send(update).await;
            });
            return None;
        }
        // The model restates the run, which a turn in flight is using.
        if session.busy.replace(true) {
            return Some(wire::error(
                id,
                BUSY,
                "a prompt is already running on this session",
            ));
        }
        let (server, id) = (Rc::clone(self), id.clone());
        let option = option.to_owned();
        self.tasks.borrow_mut().spawn_local(async move {
            let stated = match option.as_str() {
                "effort" => session.set_effort(&value).await,
                "provider" => session.set_provider(&value).await,
                "profile" => session.set_profile(&value).await,
                _ => session.set_model(&value).await.map(drop),
            };
            session.busy.set(false);
            let frame = match stated {
                Ok(_) => {
                    if option == "provider" || option == "profile" {
                        session.prepare_live();
                    }
                    let options = config_options(&session);
                    let update =
                        json!({"sessionUpdate": "config_option_update", "configOptions": options});
                    server
                        .out
                        .send(wire::response(&id, json!({"configOptions": options})))
                        .await;
                    session.chunks().send(update).await;
                    return;
                }
                Err(message) => {
                    wire::error(&id, INVALID_PARAMS, &super::updates::one_line(&message))
                }
            };
            server.out.send(frame).await;
        });
        None
    }
}
