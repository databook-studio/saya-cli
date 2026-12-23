//! `_saya/setup/profiles`: the model profiles (`[[ai.endpoints]]`) the
//! configuration declares and the phase roles (`[ai.roles]`) that name them,
//! with the layer each comes from, whether the user file can change it, and
//! whether its key resolves. Never key text; a host shown without userinfo.

use std::rc::Rc;
use std::sync::Arc;

use saya_config::{ResolvedEndpoint, SecretRef, SettingSource};
use serde_json::{Value, json};

use super::layer;
use crate::config::runtime::RuntimeConfig;
use crate::front::acp::server::Server;
use crate::front::acp::wire;

/// The most profiles one answer lists.
pub(in crate::front::acp) const MAX_PROFILES: usize = 32;

const FIELDS: [&str; 6] = [
    "provider",
    "model",
    "base_url",
    "api_key",
    "api",
    "description",
];

/// How strongly a layer decides: the profile belongs to the strongest layer
/// that states any of its fields.
fn rank(layer: &str) -> u8 {
    match layer {
        "cli" => 4,
        "env" => 3,
        "project" => 2,
        "user" => 1,
        _ => 0,
    }
}

fn profile_layer(runtime: &RuntimeConfig, name: &str) -> &'static str {
    let strongest = FIELDS
        .iter()
        .filter_map(|field| {
            let key = format!("ai.endpoints[{name:?}].{field}");
            runtime.resolved.provenance.get(&key)
        })
        .map(|origin| layer(&origin.source))
        .max_by_key(|layer| rank(layer))
        .unwrap_or("user");
    // A declared profile no layer states a field of still lives in the file
    // that declared it; only a stronger layer's statement changes that.
    if strongest == "default" {
        "user"
    } else {
        strongest
    }
}

fn host_of(base_url: Option<&str>) -> Option<String> {
    let url = url::Url::parse(base_url?).ok()?;
    let host = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    })
}

fn row(
    runtime: &RuntimeConfig,
    endpoint: &ResolvedEndpoint,
    resolver: &dyn saya_config::SecretResolver,
) -> Value {
    let layer = profile_layer(runtime, &endpoint.name);
    let ai = crate::agent::endpoint_ai::endpoint_ai(&runtime.resolved.ai, endpoint);
    let problem = crate::agent::missing_key::unavailable(&ai, resolver);
    let mut row = json!({
        "name": endpoint.name,
        "provider": endpoint.provider.as_str(),
        "model": endpoint.model,
        "layer": layer,
        "editable": layer == "user",
        "usable": problem.is_none(),
    });
    if let Some(host) = host_of(endpoint.base_url.as_deref()) {
        row["endpointHost"] = json!(host);
    }
    if let Some(shown) = endpoint
        .base_url
        .as_deref()
        .and_then(crate::setup::shown_base_url)
    {
        row["baseUrl"] = json!(shown);
    }
    match endpoint.api_key.as_ref() {
        Some(SecretRef::Keyring { keyring }) => row["keyName"] = json!(keyring),
        Some(SecretRef::Env { env }) => row["keyEnvVar"] = json!(env),
        _ => {}
    }
    if let Some(description) = endpoint.description.as_deref() {
        row["description"] = json!(description);
    }
    if let Some(problem) = problem {
        row["problem"] = json!(crate::front::acp::updates::one_line(&problem));
    }
    row
}

/// The answer for the configuration in force.
pub(in crate::front::acp) fn answer(
    runtime: &RuntimeConfig,
    keys: Arc<dyn saya_config::KeyStore>,
) -> Value {
    let resolver =
        saya_config::MapSecretResolver::new(runtime.secret_values.clone()).with_key_store(keys);
    let profiles: Vec<Value> = runtime
        .resolved
        .endpoints
        .values()
        .filter(|endpoint| endpoint.name != saya_config::ORCHESTRATOR_ROLE)
        .take(MAX_PROFILES)
        .map(|endpoint| row(runtime, endpoint, &resolver))
        .collect();
    let layer_of = |path: &str| {
        runtime
            .resolved
            .provenance
            .get(path)
            .map_or("user", |origin| match &origin.source {
                SettingSource::Default | SettingSource::WindowDerived => "user",
                other => layer(other),
            })
    };
    let mut roles = serde_json::Map::new();
    for role in saya_config::ROLE_NAMES {
        let Some(name) = runtime.resolved.roles.get(role) else {
            continue;
        };
        let layer = layer_of(&format!("ai.roles.{role}"));
        roles.insert(
            role.to_owned(),
            json!({"profile": name, "layer": layer, "editable": layer == "user"}),
        );
    }
    let fallback = &runtime.resolved.roles.fallback;
    if !fallback.is_empty() {
        let layer = layer_of("ai.roles.fallback");
        roles.insert(
            "fallback".to_owned(),
            json!({"profiles": fallback, "layer": layer, "editable": layer == "user"}),
        );
    }
    let (auto, when) = (
        runtime.resolved.roles.review_auto,
        runtime.resolved.roles.escalation_when,
    );
    let setting = |path: &str, value: &str, key: &str| {
        let layer = layer_of(path);
        json!({key: value, "layer": layer, "editable": layer == "user"})
    };
    let auto = match auto {
        saya_config::ReviewAuto::Off => "off",
        saya_config::ReviewAuto::AfterChanges => "after_changes",
    };
    let when = match when {
        saya_config::EscalationWhen::Off => "off",
        saya_config::EscalationWhen::Ask => "ask",
        saya_config::EscalationWhen::Auto => "auto",
    };
    json!({"profiles": profiles, "roles": roles,
        "review": setting("ai.review.auto", auto, "auto"),
        "escalation": setting("ai.escalation.when", when, "when")})
}

impl Server {
    pub(in crate::front::acp) fn setup_profiles(self: &Rc<Self>, id: &Value) -> Option<String> {
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let loader = Arc::clone(&server.settings.runtime);
            let home = server.settings.config_home.clone();
            let keys = Arc::clone(&server.settings.keys);
            // The key store may block (a platform prompt): off the session thread.
            let read = move || loader(&home).map(|runtime| answer(&runtime, keys));
            let frame = match tokio::task::spawn_blocking(read).await {
                Ok(Ok(answer)) => wire::response(&id, answer),
                Ok(Err(error)) => {
                    let words = format!("the configuration could not be read: {error}");
                    wire::error(
                        &id,
                        wire::BUSY,
                        &crate::front::acp::updates::one_line(&words),
                    )
                }
                Err(_) => wire::error(&id, wire::INTERNAL_ERROR, "the profiles could not be read"),
            };
            reply.send(frame).await;
        });
        None
    }
}
