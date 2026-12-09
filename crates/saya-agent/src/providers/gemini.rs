use super::{
    attribution,
    auth::{ReadyAuth, RequestAuth},
    gemini_request, gemini_response,
    http::RetryPolicy,
    settings::ProviderSettings,
};
use crate::{
    CancellationToken, ChatProvider, ChatRequest, ChatResponse, ControlledProviderError,
    PhysicalAttemptControl, ProviderError, ProviderEvent, ProviderStream,
};
use async_trait::async_trait;
use futures_util::stream;

/// Gemini API provider implementation.
pub struct GeminiProvider {
    client: reqwest::Client,
    settings: ProviderSettings,
    api_key: Option<String>,
    /// A bearer credential that replaces the `x-goog-api-key` header: the
    /// Vertex AI route.
    auth: Option<RequestAuth>,
}

impl GeminiProvider {
    /// Creates a new `GeminiProvider` with the given settings and optional API key.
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
        // Redirects are refused outright: `base_url` is user-configurable, so
        // a misconfigured or hostile endpoint could answer 307 and have the
        // default policy replay the POST to another host — prompt plus
        // database-derived context in the body, and the `x-goog-api-key`
        // header untouched by reqwest's cross-host strip (which removes only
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
}

#[async_trait]
impl ChatProvider for GeminiProvider {
    fn name(&self) -> &str {
        "gemini"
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
        let value = self
            .fetch_value(request, CancellationToken::new(), None)
            .await
            .map_err(super::http::provider_error)?;
        gemini_response::parse(value)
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

impl GeminiProvider {
    async fn stream_inner(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
        attempts: Option<&mut PhysicalAttemptControl<'_>>,
    ) -> Result<ProviderStream, ControlledProviderError> {
        let value = self.fetch_value(request, cancellation, attempts).await?;
        let response = match gemini_response::parse(value.clone()) {
            Ok(response) => response,
            Err(error @ ProviderError::OutputTruncated { .. }) => {
                // The paid usage of a capped response is delivered ahead of
                // the typed error: the loop charges only usage a stream emits.
                let mut items = Vec::with_capacity(2);
                if let Some(usage) = gemini_response::usage(&value) {
                    items.push(Ok(ProviderEvent::Usage(usage)));
                }
                items.push(Err(error));
                return Ok(Box::pin(stream::iter(items)));
            }
            Err(error) => return Err(error.into()),
        };
        let mut events = if response.message.tool_calls.is_empty() {
            vec![
                ProviderEvent::TextDelta(response.message.content),
                ProviderEvent::Done,
            ]
        } else {
            vec![
                ProviderEvent::ToolCalls(response.message.tool_calls),
                ProviderEvent::Done,
            ]
        };
        if let Some(usage) = response.usage {
            events.insert(0, ProviderEvent::Usage(usage));
        }
        Ok(Box::pin(stream::iter(events.into_iter().map(Ok))))
    }

    async fn fetch_value(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
        mut attempts: Option<&mut PhysicalAttemptControl<'_>>,
    ) -> Result<serde_json::Value, ControlledProviderError> {
        let model = request.model.clone();
        let request_model = model.clone();
        let max_output_tokens = self.settings.max_output_tokens;
        let mut request = request;
        request.reasoning_effort = self
            .settings
            .effective_reasoning_effort(request.reasoning_effort);
        let body =
            gemini_request::build_body(request, max_output_tokens, Some(self.settings.temperature));
        let url = self
            .settings
            .url_style
            .model_endpoint(self.settings.base_url.as_deref(), &model, "generateContent")
            .unwrap_or_else(|| {
                let root = self
                    .settings
                    .base_url
                    .as_deref()
                    .unwrap_or("https://generativelanguage.googleapis.com/v1beta")
                    .trim_end_matches('/');
                format!("{root}/models/{model}:generateContent")
            });
        if let Some(control) = attempts.as_deref_mut() {
            control.bind_request(crate::PhysicalRequestMetadata::new(
                "gemini",
                &request_model,
                &url,
                max_output_tokens,
            )?)?;
        }
        let ready = match &self.auth {
            Some(auth) => Some(auth.ready().await?),
            None => None,
        };
        let mut response = self
            .send_once(
                &url,
                &body,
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
                .send_once(&url, &body, Some(&fresh), &cancellation, attempts)
                .await;
        }
        let response = response?;
        let request_timeout = self.request_timeout_bound();

        let value: serde_json::Value = tokio::select! {
            _ = cancellation.cancelled() => return Err(ProviderError::Cancelled.into()),
            value = tokio::time::timeout(
                request_timeout,
                super::http::read_json(response, crate::MAX_STREAM_BYTES),
            ) => value
                .map_err(|_| ProviderError::Request(format!(
                    "provider request timed out while reading the response from {url}"
                )))??,
        };

        Ok(value)
    }
}

impl GeminiProvider {
    /// Gemini is non-streaming: the whole request is one read, so the total
    /// deadline is the read timeout.
    fn request_timeout_bound(&self) -> std::time::Duration {
        self.settings.timeout.min(self.settings.request_timeout)
    }

    /// One establishment of the request with the retry schedule and deadlines
    /// of [`ProviderSettings`], authenticated with `ready` when there is one.
    async fn send_once(
        &self,
        url: &str,
        body: &serde_json::Value,
        ready: Option<&ReadyAuth>,
        cancellation: &CancellationToken,
        attempts: Option<&mut PhysicalAttemptControl<'_>>,
    ) -> Result<reqwest::Response, ControlledProviderError> {
        let build = || {
            let request =
                attribution::apply(self.client.post(url).json(body), &self.settings, "gemini");
            match (ready, self.api_key.as_deref()) {
                (Some(ready), _) => ready.apply(request),
                (None, Some(key)) => request.header("x-goog-api-key", key),
                (None, None) => request,
            }
        };
        let retry = RetryPolicy::new(&self.settings.retry_delays);
        let timeout = self.request_timeout_bound();
        match attempts {
            Some(control) => {
                super::http::send_stream_controlled(
                    build,
                    retry,
                    cancellation,
                    url,
                    timeout,
                    control,
                )
                .await
            }
            None => super::http::send_stream(build, retry, cancellation, url, timeout)
                .await
                .map_err(ControlledProviderError::from),
        }
    }
}
