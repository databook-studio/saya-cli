//! Telling a runtime from a random service on its port.
//!
//! Each runtime is recognised by an answer only it gives: Ollama's tag list,
//! LM Studio's own `/api/v0/models`, llama.cpp's `/props`, and the `vllm`
//! owner on vLLM's model list. A service that answers 200 with anything else
//! is not a runtime, and a runtime with no models has nothing to offer.

use std::time::Duration;

use futures_util::{StreamExt as _, stream};
use serde_json::Value;

use super::{Found, LocalModel, Runtime, Target, ToolSupport};
use crate::chat::pick::{Fetch, MAX_ENTRIES, fetch_bytes};

/// Capability lookups per Ollama discovery: one request per model is bounded.
const SHOW_CAP: usize = 16;
/// Capability lookups in flight at once.
const SHOW_PARALLEL: usize = 4;

/// The time bounds of one probe request.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Window {
    pub(crate) connect: Duration,
    pub(crate) total: Duration,
}

/// The one request shape every probe uses.
pub(super) fn probe_fetch(url: &str, json_body: Option<String>, window: Window) -> Fetch<'_> {
    Fetch {
        url,
        timeout: window.total,
        connect_timeout: Some(window.connect),
        no_proxy: true,
        bearer: None,
        json_body,
    }
}

async fn get(target: &Target, path: &str, window: Window) -> Option<Value> {
    request(target, path, None, window).await
}

async fn request(
    target: &Target,
    path: &str,
    json_body: Option<String>,
    window: Window,
) -> Option<Value> {
    let url = format!("{}{path}", target.origin());
    let body = fetch_bytes(&probe_fetch(&url, json_body, window))
        .await
        .ok()?;
    serde_json::from_slice(&body).ok()
}

/// The runtime at `target` and its models, or `None` when nothing there
/// answers as that runtime.
pub(crate) async fn identify(target: &Target, window: Window) -> Option<Found> {
    let (base_url, ids) = match target.runtime {
        Runtime::Ollama => (
            target.origin(),
            ollama_ids(&get(target, "/api/tags", window).await?)?,
        ),
        Runtime::LmStudio => (
            format!("{}/v1", target.origin()),
            lm_studio_ids(&get(target, "/api/v0/models", window).await?)?,
        ),
        Runtime::LlamaCpp => {
            llama_cpp_identity(&get(target, "/props", window).await?)?;
            (
                format!("{}/v1", target.origin()),
                openai_ids(&get(target, "/v1/models", window).await?, None)?,
            )
        }
        Runtime::Vllm => (
            format!("{}/v1", target.origin()),
            openai_ids(&get(target, "/v1/models", window).await?, Some("vllm"))?,
        ),
    };
    if ids.is_empty() {
        return None;
    }
    let truncated = ids.len() > MAX_ENTRIES;
    let ids: Vec<String> = ids.into_iter().take(MAX_ENTRIES).collect();
    let models = if target.runtime.is_ollama() {
        ollama_models(target, ids, window).await
    } else {
        ids.into_iter()
            .map(|id| LocalModel {
                id,
                tools: ToolSupport::Unknown,
            })
            .collect()
    };
    Some(Found {
        runtime: target.runtime,
        base_url,
        models,
        truncated,
    })
}

pub(super) fn ollama_ids(body: &Value) -> Option<Vec<String>> {
    body.get("models")?
        .as_array()?
        .iter()
        .map(|entry| entry.get("name")?.as_str().map(str::to_owned))
        .collect()
}

pub(super) fn lm_studio_ids(body: &Value) -> Option<Vec<String>> {
    let mut ids = Vec::new();
    for entry in body.get("data")?.as_array()? {
        let id = entry.get("id")?.as_str()?;
        // The `type` field is LM Studio's own; embedding models cannot chat.
        if entry.get("type")?.as_str()? != "embeddings" {
            ids.push(id.to_owned());
        }
    }
    Some(ids)
}

pub(super) fn llama_cpp_identity(body: &Value) -> Option<()> {
    body.get("default_generation_settings")?
        .as_object()
        .map(|_| ())
}

pub(super) fn openai_ids(body: &Value, owner: Option<&str>) -> Option<Vec<String>> {
    body.get("data")?
        .as_array()?
        .iter()
        .map(|entry| {
            if let Some(owner) = owner
                && entry.get("owned_by")?.as_str()? != owner
            {
                return None;
            }
            entry.get("id")?.as_str().map(str::to_owned)
        })
        .collect()
}

pub(super) fn ollama_tools(body: &Value) -> ToolSupport {
    match body.get("capabilities").and_then(Value::as_array) {
        Some(list) if list.iter().any(|cap| cap.as_str() == Some("tools")) => ToolSupport::Yes,
        Some(_) => ToolSupport::No,
        None => ToolSupport::Unknown,
    }
}

async fn ollama_models(target: &Target, ids: Vec<String>, window: Window) -> Vec<LocalModel> {
    stream::iter(ids.into_iter().enumerate())
        .map(|(index, id)| async move {
            let tools = if index < SHOW_CAP {
                let body = serde_json::json!({ "model": id }).to_string();
                match request(target, "/api/show", Some(body), window).await {
                    Some(answer) => ollama_tools(&answer),
                    None => ToolSupport::Unknown,
                }
            } else {
                ToolSupport::Unknown
            };
            LocalModel { id, tools }
        })
        .buffered(SHOW_PARALLEL)
        .collect()
        .await
}
