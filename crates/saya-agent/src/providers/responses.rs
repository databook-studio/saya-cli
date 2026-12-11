//! The OpenAI Responses API provider (`POST /v1/responses`), stateless.
//!
//! Selected by `api = "responses"`; chat completions stays the default and is
//! served by [`super::openai`] untouched. Establishment, retries, deadlines,
//! redirects and the physical-attempt lifecycle follow the chat adapter.

use super::{
    attribution,
    auth::{ReadyAuth, RequestAuth},
    http::{RetryPolicy, send_stream, send_stream_controlled},
    responses_request::ResponsesRequest,
    responses_stream,
    settings::ProviderSettings,
};
use crate::{
    CancellationToken, ChatProvider, ChatRequest, ChatResponse, ControlledProviderError,
    PhysicalAttemptControl, PhysicalRequestMetadata, ProviderError, ProviderStream,
    ReasoningEffort,
};
use async_trait::async_trait;
use std::time::Duration;

/// The protocol name the quirk table keys the Responses rows on.
const PROTOCOL: &str = "openai_responses";

pub struct OpenAiResponsesProvider {
    client: reqwest::Client,
    settings: ProviderSettings,
    auth: Option<RequestAuth>,
}

impl OpenAiResponsesProvider {
    pub fn new(settings: ProviderSettings, api_key: Option<&str>) -> Result<Self, ProviderError> {
        Self::with_auth(settings, api_key.map(RequestAuth::bearer))
    }

    /// A provider that authenticates with `auth`: a vendor header such as
    /// Azure's `api-key`, or a bearer token source, where [`Self::new`] sends
    /// a static bearer key. The URL shape comes from `settings.url_style`.
    pub fn with_auth(
        settings: ProviderSettings,
        auth: Option<RequestAuth>,
    ) -> Result<Self, ProviderError> {
        settings.validate_retries()?;
        settings.url_style.validate(settings.base_url.as_deref())?;
        // Redirects are refused: `base_url` is user-configurable, and a
        // replayed POST would carry the prompt and database-derived context to
        // another host.
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| ProviderError::Configuration("HTTP client unavailable".into()))?;
        Ok(Self {
            client,
            settings,
            auth,
        })
    }
}

#[async_trait]
impl ChatProvider for OpenAiResponsesProvider {
    fn name(&self) -> &str {
        "openai-responses"
    }
    fn carries_user_images(&self) -> bool {
        true
    }
    fn retry_delays(&self) -> Vec<Duration> {
        self.settings.retry_delays.clone()
    }
    fn max_output_tokens(&self) -> Option<u32> {
        self.settings.max_output_tokens
    }
    fn configured_reasoning_effort(&self) -> Option<ReasoningEffort> {
        self.settings.reasoning_effort
    }
    fn request_timeout(&self) -> Duration {
        self.settings.request_timeout
    }
    fn stall_timeout(&self) -> Duration {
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

impl OpenAiResponsesProvider {
    async fn stream_inner(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
        mut attempts: Option<&mut PhysicalAttemptControl<'_>>,
    ) -> Result<ProviderStream, ControlledProviderError> {
        let request_model = request.model.clone();
        let max_output_tokens = self.settings.max_output_tokens;
        // The caller's effort when it stated one, else the operator's.
        let mut request = request;
        request.reasoning_effort = self
            .settings
            .effective_reasoning_effort(request.reasoning_effort);
        let body = ResponsesRequest::from_request(
            request,
            self.settings.temperature,
            max_output_tokens,
            &self.settings.quirks(PROTOCOL),
        );
        let url = self.settings.url_style.endpoint(
            self.settings.base_url.as_deref(),
            "https://api.openai.com/v1",
            &request_model,
            "responses",
        );
        if let Some(control) = attempts.as_deref_mut() {
            let projection_size_bytes = serde_json::to_vec(&body)
                .map_err(|_| {
                    ProviderError::Request("request projection serialization failed".into())
                })?
                .len();
            control.bind_request(PhysicalRequestMetadata::new(
                "openai",
                &request_model,
                &url,
                max_output_tokens,
            )?)?;
            control.bind_projection_size_bytes(projection_size_bytes)?;
            control.bind_cache_key_digest(
                body.prompt_cache_key()
                    .and_then(|key| u64::from_str_radix(key, 16).ok()),
            )?;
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
        // sent once more; any other credential, or a second rejection, is the
        // answer.
        if let (Some(auth), Some(used), Err(error)) = (&self.auth, ready.as_ref(), &response)
            && let Some(fresh) = auth.refreshed_after(used, error).await?
        {
            response = self
                .send_once(&url, &body, Some(&fresh), &cancellation, attempts)
                .await;
        }
        let response = response?;
        Ok(responses_stream::parse(
            response,
            cancellation,
            self.settings.idle_timeout,
            self.settings.request_timeout,
            self.settings.stall_timeout,
        ))
    }
}

impl OpenAiResponsesProvider {
    /// One establishment of the request, with the retry schedule and
    /// deadlines of [`ProviderSettings`], authenticated with `ready`.
    async fn send_once(
        &self,
        url: &str,
        body: &ResponsesRequest,
        ready: Option<&ReadyAuth>,
        cancellation: &CancellationToken,
        attempts: Option<&mut PhysicalAttemptControl<'_>>,
    ) -> Result<reqwest::Response, ControlledProviderError> {
        let build = || {
            let request =
                attribution::apply(self.client.post(url).json(body), &self.settings, "openai");
            match ready {
                Some(ready) => ready.apply(request),
                None => request,
            }
        };
        let retry = RetryPolicy::new(&self.settings.retry_delays);
        let timeout = self.settings.timeout.min(self.settings.request_timeout);
        match attempts {
            Some(control) => {
                send_stream_controlled(build, retry, cancellation, url, timeout, control).await
            }
            None => send_stream(build, retry, cancellation, url, timeout)
                .await
                .map_err(ControlledProviderError::from),
        }
    }
}
