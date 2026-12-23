//! `_saya/setup/models`: the models a provider offers, with what the catalogue
//! knows of each. The live list is the existing bounded fetch the pickers use,
//! asked with the named key (the keyring entry, else the provider's variable)
//! resolved here; when it fails, or the protocol has no listing, the answer is
//! the catalogue with `live: false` and one redacted line saying why. Answers
//! are cached per provider and address for ten minutes.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use saya_config::ModelInfo;
use serde_json::{Value, json};

use super::server::Server;
use super::setup::{base_url, field};
use super::setup_catalog::{Entry, find};
use super::updates::one_line;
use super::wire::{self, INVALID_PARAMS};
use crate::chat::pick::{FetchSpec, Listing, fetch_models};

/// Rows one answer carries, and the live listing's window.
pub(super) const MAX_ROWS: usize = 500;
pub(super) const FETCH_SECONDS: u64 = 20;
const CACHE_SECONDS: u64 = 600;
const MAX_CACHED: usize = 16;

/// A finished answer, kept until it is ten minutes old.
pub(super) struct Cached {
    at: Instant,
    answer: Value,
}

pub(super) type Cache = BTreeMap<(String, String), Cached>;

fn row(id: &str, window: Option<u64>, source: &str) -> Value {
    let info: Option<&ModelInfo> = saya_config::model_info(id);
    let mut row = json!({"id": id, "source": source});
    let window = info.and_then(|info| info.context_window_tokens).or(window);
    if let Some(tokens) = window {
        row["contextWindow"] = json!(tokens);
    }
    if let Some(info) = info {
        let facts = [
            ("maxOutput", info.max_output_tokens.map(|n| json!(n))),
            ("images", info.accepts_images.map(|b| json!(b))),
            ("tools", info.tool_calls.map(|b| json!(b))),
            ("reasoning", info.reasoning_effort.map(|b| json!(b))),
        ];
        for (key, value) in facts {
            if let Some(value) = value {
                row[key] = value;
            }
        }
        if let Some(price) = info.price {
            let usd = |micros: u64| micros as f64 / 1_000_000.0;
            row["price"] = json!({
                "input": usd(price.input_micros_per_mtok),
                "output": usd(price.output_micros_per_mtok),
            });
            if let Some(cached) = price.cached_input_micros_per_mtok {
                row["price"]["cachedInput"] = json!(usd(cached));
            }
        }
    }
    row
}

fn catalogue(entry: &Entry) -> Vec<Value> {
    let preset = entry.name.preset().map(|row| row.name);
    saya_config::models_for(entry.name.protocol(), preset)
        .iter()
        .take(MAX_ROWS)
        .map(|info| row(info.id, None, "catalogue"))
        .collect()
}

struct Request {
    entry: Entry,
    base: Option<String>,
    key_name: Option<String>,
    refresh: bool,
}

fn parse(params: &Value) -> Result<Request, String> {
    let id = field(params, "provider")?.ok_or("provider is required")?;
    let entry = find(id).ok_or("provider is not one `_saya/setup/providers` offers")?;
    let base = field(params, "baseUrl")?.map(str::to_owned);
    if let Some(url) = &base {
        base_url(url)?;
    }
    let key_name = field(params, "keyName")?.map(str::to_owned);
    let refresh = params
        .get("refresh")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(Request {
        entry,
        base,
        key_name,
        refresh,
    })
}

impl Server {
    pub(super) fn setup_models(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let request = match parse(params) {
            Ok(request) => request,
            Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
        };
        let slot = (
            request.entry.name.as_str().to_owned(),
            request.base.clone().unwrap_or_default(),
        );
        if !request.refresh {
            let cache = self.setup.borrow();
            let fresh = cache
                .models
                .get(&slot)
                .filter(|hit| hit.at.elapsed() < Duration::from_secs(CACHE_SECONDS));
            if let Some(hit) = fresh {
                return Some(wire::response(id, hit.answer.clone()));
            }
        }
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let answer = list(&server, &request).await;
            remember(&server, slot, &answer);
            reply.send(wire::response(&id, answer)).await;
        });
        None
    }
}

fn remember(server: &Server, slot: (String, String), answer: &Value) {
    let mut state = server.setup.borrow_mut();
    if state.models.len() >= MAX_CACHED {
        state.models.pop_first();
    }
    let kept = Cached {
        at: Instant::now(),
        answer: answer.clone(),
    };
    state.models.insert(slot, kept);
}

async fn list(server: &Rc<Server>, request: &Request) -> Value {
    let settings = &server.settings;
    let secrets = (settings.runtime)(&settings.config_home)
        .map(|runtime| runtime.secret_values)
        .unwrap_or_default();
    let keys = Arc::clone(&settings.keys);
    let key = match request.key_name.clone() {
        Some(name) => tokio::task::spawn_blocking(move || keys.get(&name).ok())
            .await
            .ok()
            .flatten(),
        None => None,
    };
    let key = key.or_else(|| {
        let var = request.entry.key_env?;
        secrets.get(var).filter(|value| !value.is_empty()).cloned()
    });
    let preset_base = request
        .entry
        .name
        .preset()
        .map(|row| row.base_url.to_owned())
        .filter(|url| !url.is_empty());
    let spec = FetchSpec {
        protocol: request.entry.name.protocol(),
        base_url: request.base.clone().or(preset_base),
        key,
        timeout: Duration::from_secs(FETCH_SECONDS),
    };
    let fallback = |words: &str| json!({"models": catalogue(&request.entry), "live": false, "message": one_line(words)});
    match fetch_models(&spec).await {
        Listing::Listed(models) => {
            let rows: Vec<Value> = models
                .iter()
                .take(MAX_ROWS)
                .map(|model| {
                    let mut row = row(&model.id, model.context_window_tokens, "live");
                    if model.chat == Some(false) {
                        row["chat"] = json!(false);
                    }
                    row
                })
                .collect();
            json!({"models": rows, "live": true, "fetchedAt": now()})
        }
        Listing::Failed(reason) => {
            fallback(&format!("the provider's list could not be read: {reason}"))
        }
        Listing::Unsupported => {
            fallback("this provider has no model list to ask; showing the catalogue")
        }
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
