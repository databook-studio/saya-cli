use super::{
    attribution,
    auth::{ReadyAuth, RequestAuth},
    http::{RetryPolicy, send_stream},
    openai_request::OpenAiRequest,
    openai_stream,
    settings::ProviderSettings,
};
use crate::{
    CancellationToken, ChatProvider, ChatRequest, ChatResponse, ControlledProviderError,
    PhysicalAttemptControl, ProviderError, ProviderStream, ReasoningEffort,
};
use async_trait::async_trait;

// The Responses adapter derives its cache key with the same hash.
pub(super) use super::openai_request::fnv1a_hex;

pub struct OpenAiCompatibleProvider {
    client: reqwest::Client,
    settings: ProviderSettings,
    auth: Option<RequestAuth>,
}

impl OpenAiCompatibleProvider {
    pub fn new(settings: ProviderSettings, api_key: Option<&str>) -> Result<Self, ProviderError> {
        Self::with_auth(settings, api_key.map(RequestAuth::bearer))
    }

    /// A provider that authenticates with `auth`: a vendor header or a bearer
    /// token source, where [`Self::new`] sends a static bearer key.
    pub fn with_auth(
        settings: ProviderSettings,
        auth: Option<RequestAuth>,
    ) -> Result<Self, ProviderError> {
        settings.validate_retries()?;
        settings.url_style.validate(settings.base_url.as_deref())?;
        // Establishment is bounded per request; stream bodies are bounded by
        // the parser's per-chunk idle timeout instead of a total cap.
        // Redirects are refused outright: `base_url` is user-configurable, so
        // a misconfigured or hostile endpoint could answer 307 and have the
        // default policy replay the POST — prompt plus database-derived
        // context — to another host. (`Authorization` would be stripped on
        // the cross-host hop; the prompt body would not.)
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
            auth: api_key.map(RequestAuth::bearer),
        })
    }
}

#[async_trait]
impl ChatProvider for OpenAiCompatibleProvider {
    fn name(&self) -> &str {
        "openai-compatible"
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
    fn configured_reasoning_effort(&self) -> Option<ReasoningEffort> {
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

impl OpenAiCompatibleProvider {
    async fn stream_inner(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
        mut attempts: Option<&mut PhysicalAttemptControl<'_>>,
    ) -> Result<ProviderStream, ControlledProviderError> {
        let request_model = request.model.clone();
        let max_output_tokens = self.settings.max_output_tokens;
        // The caller's effort when it stated one, the operator's configured
        // effort otherwise, and nothing at all when neither did — in which
        // case the body is byte-identical to a saya without the setting.
        let mut request = request;
        request.reasoning_effort = self
            .settings
            .effective_reasoning_effort(request.reasoning_effort);
        let body = OpenAiRequest::from_request(
            request,
            self.settings.temperature,
            max_output_tokens,
            &self.settings.quirks("openai"),
        );
        let url = self.settings.url_style.endpoint(
            self.settings.base_url.as_deref(),
            "https://api.openai.com/v1",
            &request_model,
            "chat/completions",
        );
        if let Some(control) = attempts.as_deref_mut() {
            let projection_size_bytes = serde_json::to_vec(&body)
                .map_err(|_| {
                    ProviderError::Request("request projection serialization failed".into())
                })?
                .len();
            control.bind_request(crate::PhysicalRequestMetadata::new(
                "openai",
                &request_model,
                &url,
                max_output_tokens,
            )?)?;
            control.bind_projection_size_bytes(projection_size_bytes)?;
            control.bind_cache_key_digest(
                body.prompt_cache_key
                    .as_deref()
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
        Ok(openai_stream::parse(
            response,
            cancellation,
            self.settings.idle_timeout,
            self.settings.request_timeout,
            self.settings.stall_timeout,
        ))
    }
}

impl OpenAiCompatibleProvider {
    /// One establishment of the request, with the retry schedule and deadlines
    /// of [`ProviderSettings`], authenticated with `ready` when there is one.
    async fn send_once(
        &self,
        url: &str,
        body: &OpenAiRequest,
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
        // Establishment may not outlast the total request deadline either.
        let timeout = self.settings.timeout.min(self.settings.request_timeout);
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
            None => send_stream(build, retry, cancellation, url, timeout)
                .await
                .map_err(ControlledProviderError::from),
        }
    }
}

#[cfg(test)]
#[path = "openai/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "quirks_wire_tests.rs"]
mod quirks_wire_tests;
