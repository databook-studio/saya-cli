//! `_saya/setup/settings`: the allowlisted advanced `[ai]` settings with the
//! value in force and the layer that decides it. Only a value the user file
//! (or the default) decides can be changed from here: a stronger layer would
//! override whatever is written.

use std::rc::Rc;
use std::sync::Arc;

use saya_config::SettingSource;
use serde_json::{Value, json};

#[path = "setup_profiles.rs"]
mod profiles;

use super::server::Server;
use super::wire;
use crate::config::runtime::RuntimeConfig;
use crate::setup::ai_settings::{ALLOWED, current};

/// The wire name of the layer that wins.
pub(super) fn layer(source: &SettingSource) -> &'static str {
    match source {
        SettingSource::Default | SettingSource::WindowDerived => "default",
        SettingSource::UserFile => "user",
        SettingSource::ProjectFile => "project",
        SettingSource::EnvFile { .. }
        | SettingSource::Env { .. }
        | SettingSource::AutoEnv { .. } => "env",
        SettingSource::Cli { .. } | SettingSource::Prompt => "cli",
    }
}

/// The winning layer of an allowlisted key; no record means the default.
pub(super) fn layer_of(runtime: &RuntimeConfig, key: &str) -> &'static str {
    runtime
        .resolved
        .provenance
        .get(&format!("ai.{key}"))
        .map_or("default", |origin| layer(&origin.source))
}

pub(super) fn values(runtime: &RuntimeConfig) -> Value {
    let rows: Vec<Value> = ALLOWED
        .iter()
        .map(|(key, _)| {
            let layer = layer_of(runtime, key);
            json!({
                "path": format!("ai.{key}"),
                "value": current(&runtime.resolved.ai, key),
                "layer": layer,
                "editable": matches!(layer, "default" | "user"),
            })
        })
        .collect();
    json!({
        "values": rows,
        "allowBypassInEditors": flag(
            runtime,
            "permissions.allow_bypass_in_editors",
            crate::config::runtime::allow_bypass_in_editors(runtime),
        ),
        "memoryChoices": flag(runtime, "memory.choices", runtime.resolved.memory.choices),
    })
}

/// An on/off key that is the user's alone, so always editable from here, with
/// the layer that says so.
fn flag(runtime: &RuntimeConfig, key: &str, value: bool) -> Value {
    let layer = runtime
        .resolved
        .provenance
        .get(key)
        .map_or("default", |origin| layer(&origin.source));
    json!({"value": value, "layer": layer, "editable": true})
}

impl Server {
    pub(super) fn setup_settings(self: &Rc<Self>, id: &Value) -> Option<String> {
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let loader = Arc::clone(&server.settings.runtime);
            let home = server.settings.config_home.clone();
            let loaded = tokio::task::spawn_blocking(move || loader(&home).map(|r| values(&r)));
            let frame = match loaded.await {
                Ok(Ok(answer)) => wire::response(&id, answer),
                Ok(Err(error)) => {
                    let words = format!("the configuration could not be read: {error}");
                    wire::error(&id, wire::BUSY, &super::updates::one_line(&words))
                }
                Err(_) => wire::error(&id, wire::INTERNAL_ERROR, "the settings could not be read"),
            };
            reply.send(frame).await;
        });
        None
    }
}
