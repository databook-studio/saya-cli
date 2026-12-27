//! `_saya/setup/check`: the same minimal request as `probe`, for a CANDIDATE
//! provider built in memory. Nothing is written. The key is only ever named:
//! the keyring entry `keyName` (the host stores the key first) or the
//! provider's own environment variable, resolved here and never echoed.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use saya_config::MapSecretResolver;
use serde_json::{Value, json};

use super::server::Server;
use super::setup::{PROBE_SECONDS, base_url, field};
use super::setup_catalog::{Entry, find};
use super::setup_cloud;
use super::updates::one_line;
use super::wire::{self, BUSY, INVALID_PARAMS};
use crate::setup::cloud_route::CloudDraft;
use crate::setup::draft::ProviderDraft;
use crate::setup::{probe_code, probe_provider};

/// A candidate as the host described it.
struct Candidate {
    entry: Entry,
    model: String,
    base_url: Option<String>,
    key_name: Option<String>,
    cloud: Option<CloudDraft>,
}

fn parse(params: &Value) -> Result<Candidate, String> {
    let id = field(params, "provider")?.ok_or("provider is required")?;
    let entry = find(id).ok_or("provider is not one `_saya/setup/providers` offers")?;
    let model = field(params, "model")?
        .ok_or("model is required")?
        .to_owned();
    let base = field(params, "baseUrl")?.map(str::to_owned);
    if let Some(url) = &base {
        base_url(url)?;
    }
    let key_name = field(params, "keyName")?.map(str::to_owned);
    if key_name
        .as_deref()
        .is_some_and(|name| saya_config::validate_new_key_name(name).is_err())
    {
        return Err(
            "keyName must be 1 to 64 characters of letters, digits, '_', '.' or '-'".into(),
        );
    }
    let cloud = match (params.get("cloud"), entry.route) {
        (None, _) => None,
        (Some(value), Some(route)) => Some(setup_cloud::draft(route, value)?),
        (Some(_), None) => return Err("cloud is only for Azure, Bedrock and Vertex".into()),
    };
    Ok(Candidate {
        entry,
        model,
        base_url: base,
        key_name,
        cloud,
    })
}

fn outcome(ok: bool, code: &str, message: &str) -> Value {
    json!({"ok": ok, "code": code, "message": one_line(message)})
}

impl Server {
    pub(super) fn setup_check(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let candidate = match parse(params) {
            Ok(candidate) => candidate,
            Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
        };
        if !self.setup.borrow_mut().begin_probe() {
            return Some(wire::error(id, BUSY, "a probe is already running"));
        }
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let answer = {
                let _slot = super::setup::ProbeSlot(&server);
                run(&server, candidate).await
            };
            reply.send(wire::response(&id, answer)).await;
        });
        None
    }
}

async fn run(server: &Rc<Server>, candidate: Candidate) -> Value {
    let settings = &server.settings;
    let (secrets, spending) = (settings.runtime)(&settings.config_home).map_or_else(
        |_| (Default::default(), crate::config::spending::of_user()),
        |runtime| (runtime.secret_values, runtime.spending),
    );
    let keys = Arc::clone(&settings.keys);
    let name = candidate.key_name.clone();
    let stored = match name {
        Some(name) => tokio::task::spawn_blocking(move || keys.get(&name).is_ok())
            .await
            .unwrap_or(false),
        None => false,
    };
    let env = candidate
        .entry
        .key_env
        .filter(|var| secrets.get(*var).is_some_and(|value| !value.is_empty()));
    let needs_key = candidate.entry.kind == "key";
    if needs_key && !stored && env.is_none() {
        let var = candidate.entry.key_env.unwrap_or("its API key variable");
        let words = format!("no API key found: store one under the key name or set {var}");
        return outcome(false, "auth", &words);
    }
    let typed = candidate.base_url.is_some() && candidate.entry.kind == "compatible";
    let preset_base = candidate
        .entry
        .name
        .preset()
        .map(|row| row.base_url.to_owned())
        .filter(|url| !url.is_empty());
    let draft = ProviderDraft {
        provider: candidate.entry.name,
        model: candidate.model,
        base_url: candidate.base_url.or(preset_base),
        api_key_env: if stored { None } else { env.map(str::to_owned) },
        api_key_keyring: if stored { candidate.key_name } else { None },
        cloud: candidate.cloud,
    };
    let resolver = MapSecretResolver::new(secrets).with_key_store(Arc::clone(&settings.keys));
    let timeout = Duration::from_secs(PROBE_SECONDS);
    let result = probe_provider::provider_within(&draft, &resolver, timeout, &spending).await;
    let code = probe_code::code(result.ok, &result.message, typed);
    outcome(result.ok, code, &result.message)
}
