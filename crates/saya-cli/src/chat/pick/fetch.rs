//! The provider's own model listing, asked for only when a picker opens.
//!
//! One GET, bounded three ways: a total timeout, a byte cap on the body and an
//! entry cap on what is kept. Redirects are refused (the key rides the
//! request), the failure sentence never carries the response body or the key,
//! and a protocol with no listing endpoint sends nothing at all.

use std::time::Duration;

use saya_config::AiProvider;
use serde::Deserialize;

use super::fetch_facts as facts;
use super::{ListedModel, Listing, MAX_ENTRIES};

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
    /// A context window, when the listing states one. OpenRouter, Together
    /// and Fireworks spell it `context_length`, Groq `context_window`, Mistral
    /// `max_context_length`. Held as raw JSON so an odd value is dropped
    /// rather than failing the whole listing.
    /// Separate fields, not aliases: a listing that carries two spellings must
    /// not fail as a duplicate.
    #[serde(default)]
    context_length: Option<serde_json::Value>,
    #[serde(default)]
    context_window: Option<serde_json::Value>,
    #[serde(default)]
    max_context_length: Option<serde_json::Value>,
    /// OpenRouter's parameter list and per-token prices (see `fetch_facts`).
    #[serde(default)]
    supported_parameters: Option<serde_json::Value>,
    #[serde(default)]
    pricing: Option<serde_json::Value>,
    /// What the model writes: OpenRouter states it under `architecture`.
    #[serde(default)]
    architecture: Option<serde_json::Value>,
    #[serde(default)]
    output_modalities: Option<serde_json::Value>,
}

impl From<OpenAiModel> for ListedModel {
    fn from(model: OpenAiModel) -> Self {
        Self {
            reasoning: facts::reasoning(model.supported_parameters.as_ref()),
            price_micros: facts::price(model.pricing.as_ref()),
            chat: facts::chat(
                model
                    .architecture
                    .as_ref()
                    .and_then(|value| value.get("output_modalities"))
                    .or(model.output_modalities.as_ref()),
            ),
            id: model.id,
            context_window_tokens: [
                &model.context_length,
                &model.context_window,
                &model.max_context_length,
            ]
            .into_iter()
            .flatten()
            .find_map(|value| value.as_u64().filter(|tokens| *tokens > 0)),
        }
    }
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
        AiProvider::Anthropic | AiProvider::Gemini | AiProvider::Bedrock => return None,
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

async fn get(spec: &FetchSpec, url: &str) -> Result<Vec<ListedModel>, String> {
    let bearer = match (&spec.key, spec.protocol) {
        (Some(key), AiProvider::Openai | AiProvider::OpenaiCompatible) => Some(key.as_str()),
        _ => None,
    };
    let body = fetch_bytes(&Fetch {
        url,
        timeout: spec.timeout,
        connect_timeout: None,
        no_proxy: false,
        bearer,
        json_body: None,
    })
    .await?;
    parse(spec.protocol, &body)
}

/// One bounded request: where, how long, and what rides along.
pub(crate) struct Fetch<'a> {
    pub(crate) url: &'a str,
    /// The total window, connect and body read included.
    pub(crate) timeout: Duration,
    /// A shorter window for the connect alone, when the caller has one.
    pub(crate) connect_timeout: Option<Duration>,
    /// Ignore proxy settings in the environment: a loopback probe must not
    /// leave the machine. Provider listings leave this off and keep honouring
    /// the proxy.
    pub(crate) no_proxy: bool,
    pub(crate) bearer: Option<&'a str>,
    /// A JSON body turns the request into a POST.
    pub(crate) json_body: Option<String>,
}

/// The one bounded fetcher every listing uses: no redirects, a total timeout,
/// a byte cap that refuses rather than truncates, and failure sentences that
/// never carry the response body or the key.
pub(crate) async fn fetch_bytes(fetch: &Fetch<'_>) -> Result<Vec<u8>, String> {
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(fetch.timeout);
    if fetch.no_proxy {
        builder = builder.no_proxy();
    }
    if let Some(connect) = fetch.connect_timeout {
        builder = builder.connect_timeout(connect);
    }
    let client = builder
        .build()
        .map_err(|_| "HTTP client unavailable".to_owned())?;
    let mut request = match &fetch.json_body {
        Some(body) => client
            .post(fetch.url)
            .header("content-type", "application/json")
            .body(body.clone()),
        None => client.get(fetch.url),
    };
    if let Some(key) = fetch.bearer {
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
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        if error.is_timeout() {
            "timed out"
        } else {
            "read failed"
        }
        .to_owned()
    })? {
        if body.len().saturating_add(chunk.len()) > MAX_BODY_BYTES {
            return Err("response too large".to_owned());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn parse(protocol: AiProvider, body: &[u8]) -> Result<Vec<ListedModel>, String> {
    let unexpected = |_| "unexpected response".to_owned();
    let ids: Vec<ListedModel> = match protocol {
        AiProvider::Ollama => serde_json::from_slice::<OllamaList>(body)
            .map_err(unexpected)?
            .models
            .into_iter()
            .map(|model| model.name.into())
            .collect(),
        _ => serde_json::from_slice::<OpenAiList>(body)
            .map_err(unexpected)?
            .data
            .into_iter()
            .map(ListedModel::from)
            .collect(),
    };
    Ok(ids
        .into_iter()
        .filter(|model| !model.id.is_empty())
        .take(MAX_ENTRIES)
        .collect())
}
