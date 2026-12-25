//! `_saya/setup/providers` (v2): every provider `saya setup` offers, cloud
//! routes included, with how it is reached and what is already connected. It
//! is the setup's own provider table ([`provider_choices`], the cloud routes)
//! in a wire shape; a key is never read out, only asked about.

use std::rc::Rc;
use std::sync::Arc;

use saya_config::{AiProvider, KeyStore};
use serde_json::{Value, json};

use super::server::Server;
use super::setup_cloud;
use super::setup_status::{MAX_MODELS, display_name};
use super::wire;
use crate::config::runtime::RuntimeConfig;
use crate::setup::cloud_route::CloudChoice;
use crate::setup::prompt_provider::{ProviderAsk, provider_choices};

/// The most providers one answer lists.
pub(super) const MAX_PROVIDERS: usize = 64;
const POPULAR: [&str; 5] = ["openai", "anthropic", "gemini", "openrouter", "ollama"];

/// One provider as the setup knows it.
pub(super) struct Entry {
    pub(super) name: saya_config::ProviderName,
    pub(super) group: &'static str,
    pub(super) kind: &'static str,
    pub(super) key_env: Option<&'static str>,
    pub(super) key_optional: bool,
    pub(super) route: Option<CloudChoice>,
    pub(super) needs_base_url: bool,
}

/// Every provider, in the order setup lists them: the five protocols, the
/// presets, then the cloud routes.
pub(super) fn entries() -> Vec<Entry> {
    let plain = provider_choices().into_iter().map(|(name, ask)| {
        let id = name.as_str();
        let kind = match ask {
            ProviderAsk::Local(_) => "local",
            ProviderAsk::Compatible => "compatible",
            ProviderAsk::Cloud(_) => "key",
        };
        let group = if POPULAR.contains(&id) {
            "popular"
        } else if kind == "compatible" {
            "custom"
        } else {
            "hosted"
        };
        Entry {
            name,
            group,
            kind,
            key_env: match ask {
                ProviderAsk::Cloud(var) => Some(var),
                _ => None,
            },
            key_optional: kind != "key",
            route: None,
            needs_base_url: kind == "compatible",
        }
    });
    let cloud = CloudChoice::ALL.into_iter().map(|route| Entry {
        name: route.provider(),
        group: "cloud",
        kind: "cloud",
        key_env: match route {
            CloudChoice::Azure => Some("AZURE_OPENAI_API_KEY"),
            CloudChoice::Bedrock => Some("AWS_BEARER_TOKEN_BEDROCK"),
            CloudChoice::Vertex => None,
        },
        key_optional: true,
        route: Some(route),
        needs_base_url: route == CloudChoice::Azure,
    });
    plain.chain(cloud).collect()
}

pub(super) fn find(id: &str) -> Option<Entry> {
    entries()
        .into_iter()
        .find(|entry| entry.name.as_str() == id)
}

pub(super) fn env_present(runtime: Option<&RuntimeConfig>, var: Option<&str>) -> bool {
    let (Some(runtime), Some(var)) = (runtime, var) else {
        return false;
    };
    runtime
        .secret_values
        .get(var)
        .is_some_and(|v| !v.is_empty())
}

/// The configured `[ai].provider`, when a layer stated one.
pub(super) fn active_id(runtime: &RuntimeConfig) -> Option<&str> {
    let stated = runtime
        .resolved
        .provenance
        .get("ai.provider")
        .is_some_and(|origin| origin.source != saya_config::SettingSource::Default);
    let ai = &runtime.resolved.ai;
    stated.then(|| ai.preset.unwrap_or_else(|| ai.provider.as_str()))
}

/// The providers a session may switch to: the configured one, and those with
/// a key in the key store or in the environment. A local runtime, a
/// compatible endpoint and a cloud route need their own settings, so only the
/// configured one counts. Asks the store whether an entry exists, never what
/// it holds.
pub(super) fn switchable(runtime: &RuntimeConfig, keys: &dyn KeyStore) -> Vec<String> {
    let active = active_id(runtime);
    entries()
        .into_iter()
        .filter(|entry| {
            let id = entry.name.as_str();
            active == Some(id)
                || (entry.kind == "key"
                    && (keys.get(id).is_ok() || env_present(Some(runtime), entry.key_env)))
        })
        .map(|entry| entry.name.as_str().to_owned())
        .collect()
}

/// The providers a host offers. `runtime` is the loaded configuration, when it
/// loads; `keys` is asked whether an entry exists, and the value is dropped.
pub(super) fn providers(runtime: Option<&RuntimeConfig>, keys: &dyn KeyStore) -> Value {
    let active = runtime.and_then(active_id);
    let rows: Vec<Value> = entries()
        .into_iter()
        .take(MAX_PROVIDERS)
        .map(|entry| {
            let id = entry.name.as_str();
            let preset = entry.name.preset();
            let default = preset.map_or_else(
                || saya_config::default_model(entry.name.protocol()),
                |row| row.model,
            );
            let mut row = json!({
                "id": id,
                "name": display_name(id),
                "needsBaseUrl": entry.needs_base_url,
                "defaultModel": default,
                "group": entry.group,
                "kind": entry.kind,
                "keyOptional": entry.key_optional,
                "connection": {
                    "active": active == Some(id),
                    "keyStored": keys.get(id).is_ok(),
                    "envKey": env_present(runtime, entry.key_env),
                },
            });
            if entry.name.protocol() != AiProvider::OpenaiCompatible || preset.is_some() {
                let models: Vec<&str> =
                    saya_config::models_for(entry.name.protocol(), preset.map(|row| row.name))
                        .iter()
                        .map(|info| info.id)
                        .take(MAX_MODELS)
                        .collect();
                row["models"] = json!(models);
            }
            if let Some(var) = entry.key_env {
                row["keyEnvVar"] = json!(var);
            }
            // The row by name, not `preset`: the plain protocols' names have
            // one too, and their address is as fixed.
            let base = match entry.kind {
                "local" => Some("http://localhost:11434"),
                _ => saya_config::preset(id)
                    .map(|row| row.base_url)
                    .filter(|url| !url.is_empty()),
            };
            if let Some(url) = base {
                row["defaultBaseUrl"] = json!(url);
            }
            if let Some(route) = entry.route {
                row["cloud"] = setup_cloud::fields(route);
            }
            row
        })
        .collect();
    json!({"providers": rows})
}

impl Server {
    pub(super) fn setup_providers(self: &Rc<Self>, id: &Value) -> Option<String> {
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let loader = Arc::clone(&server.settings.runtime);
            let home = server.settings.config_home.clone();
            let keys = Arc::clone(&server.settings.keys);
            // The key store may block (a platform prompt): off the session thread.
            let read = move || providers(loader(&home).ok().as_ref(), keys.as_ref());
            let answer = tokio::task::spawn_blocking(read)
                .await
                .unwrap_or_else(|_| json!({"providers": []}));
            reply.send(wire::response(&id, answer)).await;
        });
        None
    }
}

#[cfg(test)]
#[path = "setup_catalog_tests.rs"]
mod tests;
