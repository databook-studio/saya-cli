use super::{
    anthropic_request::{self, BodyDialect},
    anthropic_stream,
    anthropic_telemetry::thinking_telemetry,
    auth::RequestAuth,
    settings::{ProviderSettings, endpoint},
    url_style::{UrlStyle, VertexPublisher},
};
use crate::{
    CancellationToken, ChatProvider, ChatRequest, ChatResponse, ControlledProviderError,
    PhysicalAttemptControl, ProviderError, ProviderStream,
};
use async_trait::async_trait;

/// The ceiling this route sends when the operator configured none. Anthropic
/// requires `max_tokens` on every request, so the limit cannot be omitted the
/// way it can on the OpenAI-compatible, Gemini and Ollama wires.
const DEFAULT_MAX_TOKENS: u32 = 32_000;

/// Anthropic API provider implementation.
pub struct AnthropicProvider {
    client: reqwest::Client,
    settings: ProviderSettings,
    api_key: Option<String>,
    /// A bearer credential that replaces the `x-api-key` header: the Vertex
    /// AI route.
    auth: Option<RequestAuth>,
}

impl AnthropicProvider {
    /// Creates a new `AnthropicProvider` with the given settings and optional API key.
    pub fn new(settings: ProviderSettings, api_key: Option<&str>) -> Result<Self, ProviderError> {
        Self::build(settings, api_key, None)
    }

    /// A provider that authenticates with `auth` (a bearer token source on
    /// Vertex AI) instead of an API key header.
    pub fn with_auth(
        settings: ProviderSettings,
        auth: Option<RequestAuth>,
    ) -> Result<Self, ProviderError> {
        Self::build(settings, None, auth)
    }

    fn build(
        settings: ProviderSettings,
        api_key: Option<&str>,
        auth: Option<RequestAuth>,
    ) -> Result<Self, ProviderError> {
        settings.validate_retries()?;
        settings.url_style.validate(settings.base_url.as_deref())?;
        // No client-wide timeout: streaming responses are bounded per chunk
        // gap (`idle_timeout`) so long healthy generations are never killed.
        // Redirects are refused outright: `base_url` is user-configurable, so
        // a misconfigured or hostile endpoint could answer 307 and have the
        // default policy replay the POST to another host — prompt plus
        // database-derived context in the body, and the `x-api-key` header
        // untouched by reqwest's cross-host strip (which removes only
        // `Authorization` and cookie headers).
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| ProviderError::Configuration("HTTP client unavailable".into()))?;
        Ok(Self {
            client,
            settings,
            api_key: api_key.map(str::to_owned),
            auth,
        })
    }

    /// A provider over a caller-built client, so a test can resolve
    /// `openrouter.ai` to its own loopback server without touching DNS.
    #[cfg(test)]
    pub(crate) fn with_client(
        settings: ProviderSettings,
        api_key: Option<&str>,
        client: reqwest::Client,
    ) -> Result<Self, ProviderError> {
        settings.validate_retries()?;
        Ok(Self {
            client,
            settings,
            api_key: api_key.map(str::to_owned),
            auth: None,
        })
    }
}

#[async_trait]
impl ChatProvider for AnthropicProvider {
    fn name(&self) -> &str {
        "anthropic"
    }
    fn carries_user_images(&self) -> bool {
        true
    }
    fn retry_delays(&self) -> Vec<std::time::Duration> {
        self.settings.retry_delays.clone()
    }
    fn max_output_tokens(&self) -> Option<u32> {
        self.settings.max_output_tokens
    }
    fn configured_reasoning_effort(&self) -> Option<crate::ReasoningEffort> {
        self.settings.reasoning_effort
    }
    fn request_timeout(&self) -> std::time::Duration {
        self.settings.request_timeout
    }
    fn stall_timeout(&self) -> std::time::Duration {
        self.settings.stall_timeout
    }

    async fn complete(&self, request: ChatRequest) -> Result<ChatResponse, ProviderError> {
        self.collect(request).await
    }

    async fn stream(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
    ) -> Result<ProviderStream, ProviderError> {
        self.stream_inner(request, cancellation, None)
            .await
            .map_err(super::http::provider_error)
    }

    async fn stream_with_physical_attempts(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
        attempts: &mut PhysicalAttemptControl<'_>,
    ) -> Result<ProviderStream, ControlledProviderError> {
        self.stream_inner(request, cancellation, Some(attempts))
            .await
    }
}

impl AnthropicProvider {
    pub(super) fn client(&self) -> &reqwest::Client {
        &self.client
    }

    pub(super) fn settings(&self) -> &ProviderSettings {
        &self.settings
    }

    pub(super) fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }

    async fn stream_inner(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
        mut attempts: Option<&mut PhysicalAttemptControl<'_>>,
    ) -> Result<ProviderStream, ControlledProviderError> {
        let request_model = request.model.clone();
        // The caller's effort when it stated one, the operator's configured
        // effort otherwise. Resolved before anything reads it, so the beta
        // header below and the body's thinking block always agree.
        let mut request = request;
        // An effort the operator pinned in configuration is "stated" even when
        // the loop repeats it on every request; only an unconfigured policy
        // choice may use the provider's adaptive control for `low`.
        let source = if self.settings.reasoning_effort.is_none() {
            anthropic_request::EffortSource::Policy
        } else {
            anthropic_request::EffortSource::Stated
        };
        request.reasoning_effort = self
            .settings
            .effective_reasoning_effort(request.reasoning_effort);
        let quirks = self.settings.quirks("anthropic");
        let adaptive = anthropic_request::uses_adaptive(request.reasoning_effort, source, &quirks);
        let max_output_tokens = self
            .settings
            .max_output_tokens
            .unwrap_or(DEFAULT_MAX_TOKENS);
        let mut body = anthropic_request::build_body(
            request,
            max_output_tokens,
            Some(self.settings.temperature),
            source,
            &quirks,
        );
        // Claude on Vertex AI: the model is in the URL, the version in the body.
        let vertex = matches!(
            self.settings.url_style,
            UrlStyle::Vertex {
                publisher: VertexPublisher::Anthropic,
                ..
            }
        );
        let dialect = if vertex {
            BodyDialect::Vertex
        } else {
            BodyDialect::Standard
        };
        anthropic_request::apply_dialect(&mut body, dialect);
        let url = if vertex {
            self.settings.url_style.model_endpoint(
                self.settings.base_url.as_deref(),
                &request_model,
                "streamRawPredict",
            )
        } else {
            None
        }
        .unwrap_or_else(|| {
            endpoint(
                self.settings.base_url.as_deref(),
                "https://api.anthropic.com/v1",
                "messages",
            )
        });
        if let Some(control) = attempts.as_deref_mut() {
            let streamed = body.get("stream").and_then(serde_json::Value::as_bool);
            control.bind_request(
                crate::PhysicalRequestMetadata::new(
                    "anthropic",
                    &request_model,
                    &url,
                    Some(max_output_tokens),
                )?
                .with_thinking(thinking_telemetry(&body), streamed),
            )?;
        }
        let ready = match &self.auth {
            Some(auth) => Some(auth.ready().await?),
            None => None,
        };
        let wire = super::anthropic_send::Wire {
            url: &url,
            body: &body,
            adaptive,
            vertex,
        };
        let mut response = self
            .send_once(
                &wire,
                ready.as_ref(),
                &cancellation,
                attempts.as_deref_mut(),
            )
            .await;
        // A token the provider no longer accepts is refreshed and the request
        // sent once more; a second rejection is the answer.
        if let (Some(auth), Some(used), Err(error)) = (&self.auth, ready.as_ref(), &response)
            && let Some(fresh) = auth.refreshed_after(used, error).await?
        {
            response = self
                .send_once(&wire, Some(&fresh), &cancellation, attempts)
                .await;
        }
        let response = response?;
        Ok(anthropic_stream::parse(
            response,
            cancellation,
            self.settings.idle_timeout,
            self.settings.request_timeout,
            self.settings.stall_timeout,
        ))
    }
}
