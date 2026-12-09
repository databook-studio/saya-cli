//! The OpenAI Responses API provider (`POST /v1/responses`), stateless.
//!
//! Selected by `api = "responses"`; chat completions stays the default and is
//! served by [`super::openai`] untouched. Establishment, retries, deadlines,
//! redirects and the physical-attempt lifecycle follow the chat adapter.

use super::{
    attribution,
    http::{RetryPolicy, send_stream, send_stream_controlled},
    responses_request::ResponsesRequest,
    responses_stream,
    settings::{ProviderSettings, endpoint},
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
    api_key: Option<String>,
}

impl OpenAiResponsesProvider {
    pub fn new(settings: ProviderSettings, api_key: Option<&str>) -> Result<Self, ProviderError> {
        settings.validate_retries()?;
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
            api_key: api_key.map(str::to_owned),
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
        let url = endpoint(
            self.settings.base_url.as_deref(),
            "https://api.openai.com/v1",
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
        let client = &self.client;
        let key = self.api_key.as_deref();
        let build = || {
            let request =
                attribution::apply(client.post(&url).json(&body), &self.settings, "openai");
            match key {
                Some(value) => request.bearer_auth(value),
                None => request,
            }
        };
        let retry = RetryPolicy::new(&self.settings.retry_delays);
        let establishment_timeout = self.settings.timeout.min(self.settings.request_timeout);
        let response = match attempts {
            Some(control) => {
                send_stream_controlled(
                    build,
                    retry,
                    &cancellation,
                    &url,
                    establishment_timeout,
                    control,
                )
                .await?
            }
            None => send_stream(build, retry, &cancellation, &url, establishment_timeout).await?,
        };
        Ok(responses_stream::parse(
            response,
            cancellation,
            self.settings.idle_timeout,
            self.settings.request_timeout,
            self.settings.stall_timeout,
        ))
    }
}
