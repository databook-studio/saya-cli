//! The provider's own model listing, asked for only when a picker opens.
//!
//! One GET, bounded three ways: a total timeout, a byte cap on the body and an
//! entry cap on what is kept. Redirects are refused (the key rides the
//! request), the failure sentence never carries the response body or the key,
//! and a protocol with no listing endpoint sends nothing at all.

use std::time::Duration;

use saya_config::AiProvider;
use serde::Deserialize;

use super::{Listing, MAX_ENTRIES};

/// The most body bytes read; a larger answer is refused, not truncated.
pub(crate) const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// Where to ask, and with what.
#[derive(Debug, Clone)]
pub(crate) struct FetchSpec {
    pub(crate) protocol: AiProvider,
    /// The endpoint root, or `None` for the protocol's own default.
    pub(crate) base_url: Option<String>,
    /// The resolved key, sent as a bearer token to the OpenAI-compatible wire.
    pub(crate) key: Option<String>,
    pub(crate) timeout: Duration,
}

#[derive(Deserialize)]
struct OpenAiList {
    data: Vec<OpenAiModel>,
}

#[derive(Deserialize)]
struct OpenAiModel {
    id: String,
}

#[derive(Deserialize)]
struct OllamaList {
    models: Vec<OllamaModel>,
}

#[derive(Deserialize)]
struct OllamaModel {
    name: String,
}

/// Asks the provider which models it serves. Never an error: a refusal is a
/// [`Listing::Failed`] whose one-line reason the picker states.
pub(crate) async fn fetch_models(spec: &FetchSpec) -> Listing {
    let Some(url) = url(spec) else {
        return Listing::Unsupported;
    };
    match tokio::time::timeout(spec.timeout, get(spec, &url)).await {
        Ok(Ok(ids)) => Listing::Listed(ids),
        Ok(Err(reason)) => Listing::Failed(reason),
        Err(_) => Listing::Failed(format!(
            "timed out after {}s",
            spec.timeout.as_secs().max(1)
        )),
    }
}

/// The listing URL, or `None` where the session has no listing to ask.
fn url(spec: &FetchSpec) -> Option<String> {
    let (default, suffix) = match spec.protocol {
        AiProvider::Openai => ("https://api.openai.com/v1", "models"),
        AiProvider::OpenaiCompatible => ("", "models"),
        AiProvider::Ollama => ("http://localhost:11434", "api/tags"),
        AiProvider::Anthropic | AiProvider::Gemini => return None,
    };
    let base = spec.base_url.as_deref().unwrap_or(default);
    if base.is_empty() {
        return None;
    }
    let base = base.trim_end_matches('/');
    let suffix = if spec.protocol == AiProvider::Ollama && base.ends_with("/api") {
        "tags"
    } else {
        suffix
    };
    Some(format!("{base}/{suffix}"))
}

async fn get(spec: &FetchSpec, url: &str) -> Result<Vec<String>, String> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(spec.timeout)
        .build()
        .map_err(|_| "HTTP client unavailable".to_owned())?;
    let mut request = client.get(url);
    if let (Some(key), AiProvider::Openai | AiProvider::OpenaiCompatible) =
        (&spec.key, spec.protocol)
    {
        request = request.bearer_auth(key);
    }
    let mut response = request.send().await.map_err(|error| {
        if error.is_timeout() {
            "timed out".to_owned()
        } else {
            "could not connect".to_owned()
        }
    })?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "read failed".to_owned())?
    {
        if body.len().saturating_add(chunk.len()) > MAX_BODY_BYTES {
            return Err("response too large".to_owned());
        }
        body.extend_from_slice(&chunk);
    }
    parse(spec.protocol, &body)
}

fn parse(protocol: AiProvider, body: &[u8]) -> Result<Vec<String>, String> {
    let unexpected = |_| "unexpected response".to_owned();
    let ids: Vec<String> = match protocol {
        AiProvider::Ollama => serde_json::from_slice::<OllamaList>(body)
            .map_err(unexpected)?
            .models
            .into_iter()
            .map(|model| model.name)
            .collect(),
        _ => serde_json::from_slice::<OpenAiList>(body)
            .map_err(unexpected)?
            .data
            .into_iter()
            .map(|model| model.id)
            .collect(),
    };
    Ok(ids
        .into_iter()
        .filter(|id| !id.is_empty())
        .take(MAX_ENTRIES)
        .collect())
}
