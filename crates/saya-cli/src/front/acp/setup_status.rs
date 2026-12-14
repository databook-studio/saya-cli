//! `_saya/setup/status` and `_saya/setup/providers`: what the configuration
//! says today and what `saya setup` offers. Both are the existing operations
//! (`config doctor --task ai`, the setup provider menu) in a wire shape, and
//! neither carries key text: a key is only ever named.

use std::sync::Arc;

use saya_config::{AiProvider, KeyStore, MapSecretResolver, SettingSource};
use saya_types::SecretRef;
use serde_json::{Value, json};

use super::updates::one_line;
use crate::config::doctor_task::{CheckStatus, ai_readiness_with};
use crate::config::runtime::RuntimeConfig;
use crate::setup::prompt_provider::{ProviderAsk, provider_choices};

/// The most models one provider lists, and problems one status states.
pub(super) const MAX_MODELS: usize = 24;
pub(super) const MAX_PROBLEMS: usize = 8;

fn display_name(id: &str) -> String {
    if let Some(row) = saya_config::preset(id) {
        return row.display.to_owned();
    }
    match id {
        "ollama" => "Ollama",
        "openai_compatible" => "OpenAI-compatible endpoint",
        other => other,
    }
    .to_owned()
}

/// The providers `saya setup` offers a host (the cloud routes, which need
/// questions of their own, are left to the terminal), each with its default
/// model, the catalogue's model names and the conventional key variable.
pub(super) fn providers() -> Value {
    let rows: Vec<Value> = provider_choices()
        .into_iter()
        .map(|(name, ask)| {
            let default = name.preset().map_or_else(
                || saya_config::default_model(name.protocol()),
                |row| row.model,
            );
            let mut row = json!({
                "id": name.as_str(),
                "name": display_name(name.as_str()),
                "needsBaseUrl": matches!(ask, ProviderAsk::Compatible),
                "defaultModel": default,
            });
            if name.protocol() != AiProvider::OpenaiCompatible || name.preset().is_some() {
                let preset = name.preset().map(|row| row.name);
                let models: Vec<&str> = saya_config::models_for(name.protocol(), preset)
                    .iter()
                    .map(|info| info.id)
                    .take(MAX_MODELS)
                    .collect();
                row["models"] = json!(models);
            }
            if let ProviderAsk::Cloud(var) = ask {
                row["keyEnvVar"] = json!(var);
            }
            row
        })
        .collect();
    json!({"providers": rows})
}

/// The configuration as a host's first screen needs it. A load that fails is
/// a problem to show, not an error of the request.
pub(super) fn status(loaded: Result<RuntimeConfig, String>, keys: Arc<dyn KeyStore>) -> Value {
    let runtime = match loaded {
        Ok(runtime) => runtime,
        Err(error) => {
            return json!({
                "configured": false,
                "keySource": "none",
                "problems": [one_line(&error)],
            });
        }
    };
    let ai = &runtime.resolved.ai;
    let stated = runtime
        .resolved
        .provenance
        .get("ai.provider")
        .is_some_and(|origin| origin.source != SettingSource::Default);
    let resolver = MapSecretResolver::new(runtime.secret_values.clone()).with_key_store(keys);
    let readiness = ai_readiness_with(&runtime, &resolver);
    let mut problems: Vec<String> = readiness
        .checks
        .iter()
        .filter(|check| check.status == CheckStatus::Fail)
        .map(|check| one_line(&check.detail))
        .collect();
    if !stated {
        problems.insert(0, "no AI provider is configured yet".to_owned());
    }
    problems.truncate(MAX_PROBLEMS);
    let (key_source, key_name) = match &ai.api_key {
        Some(SecretRef::Env { env }) => ("env", Some(env.clone())),
        Some(SecretRef::Keyring { keyring }) => ("keyring", Some(keyring.clone())),
        Some(SecretRef::File { .. }) => ("file", None),
        None => ("none", None),
    };
    let mut answer = json!({
        "configured": stated && readiness.ready,
        "keySource": key_source,
        "problems": problems,
    });
    if stated {
        answer["provider"] = json!(ai.preset.unwrap_or_else(|| ai.provider.as_str()));
        answer["model"] = json!(ai.model);
        if let Some(host) = endpoint_host(ai) {
            answer["endpointHost"] = json!(host);
        }
    }
    if let Some(name) = key_name {
        answer["keyName"] = json!(name);
    }
    answer
}

/// The host the provider is contacted at: never a full URL, so no path, query
/// or userinfo can leave.
fn endpoint_host(ai: &saya_config::ResolvedAi) -> Option<String> {
    let on_vertex = ai
        .preset
        .and_then(saya_config::preset)
        .is_some_and(|row| row.cloud == Some(saya_config::CloudRoute::Vertex));
    let found = if on_vertex {
        crate::config::doctor::vertex_endpoint(ai)
    } else {
        crate::config::doctor::provider_endpoint(ai.provider, ai.base_url.as_deref())
    };
    found.map(|(host, _)| host)
}
