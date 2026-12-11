//! Amazon Bedrock through the Converse API: one signed (or bearer) POST to
//! `converse-stream` per request, answered with an AWS event stream.

use super::{
    bedrock_auth::BedrockAuth,
    bedrock_request, bedrock_stream, bedrock_url,
    http::{RetryPolicy, send_stream, send_stream_controlled},
    settings::ProviderSettings,
};
use crate::{
    CancellationToken, ChatProvider, ChatRequest, ChatResponse, ControlledProviderError,
    PhysicalAttemptControl, ProviderError, ProviderStream, ReasoningEffort,
};
use async_trait::async_trait;
use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

pub struct BedrockProvider {
    client: reqwest::Client,
    settings: ProviderSettings,
    region: String,
    auth: BedrockAuth,
    clock: Clock,
}

impl BedrockProvider {
    /// `region` names the regional runtime host and the signing scope; it is
    /// never guessed. `settings.base_url` replaces the host (a VPC endpoint).
    pub fn new(
        settings: ProviderSettings,
        region: &str,
        auth: BedrockAuth,
    ) -> Result<Self, ProviderError> {
        settings.validate_retries()?;
        bedrock_url::validate_region(region)?;
        // Redirects are refused outright: a redirected POST would carry the
        // prompt, and a bearer credential, to another host.
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| ProviderError::Configuration("HTTP client unavailable".into()))?;
        Ok(Self {
            client,
            settings,
            region: region.to_owned(),
            auth,
            clock: Arc::new(unix_now),
        })
    }

    /// A fixed clock, so a test sees the date each attempt is signed with.
    #[cfg(test)]
    pub(crate) fn with_clock(mut self, clock: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        self.clock = Arc::new(clock);
        self
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[async_trait]
impl ChatProvider for BedrockProvider {
    fn name(&self) -> &str {
        "bedrock"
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

impl BedrockProvider {
    async fn stream_inner(
        &self,
        request: ChatRequest,
        cancellation: CancellationToken,
        attempts: Option<&mut PhysicalAttemptControl<'_>>,
    ) -> Result<ProviderStream, ControlledProviderError> {
        let model = request.model.clone();
        let mut request = request;
        request.reasoning_effort = self
            .settings
            .effective_reasoning_effort(request.reasoning_effort);
        let quirks = self.settings.quirks("bedrock");
        let body = bedrock_request::build_body(
            request,
            self.settings.max_output_tokens,
            self.settings.temperature,
            &quirks,
        );
        let bytes = serde_json::to_vec(&body)
            .map_err(|_| ProviderError::Configuration("request could not be encoded".into()))?;
        let url = bedrock_url::stream_url(self.settings.base_url.as_deref(), &self.region, &model)?;
        let parsed = reqwest::Url::parse(&url)
            .map_err(|_| ProviderError::configuration("the Bedrock endpoint is not a valid URL"))?;
        let mut attempts = attempts;
        if let Some(control) = attempts.as_deref_mut() {
            let ceiling = body["inferenceConfig"]["maxTokens"]
                .as_u64()
                .and_then(|tokens| u32::try_from(tokens).ok());
            control.bind_request(
                crate::PhysicalRequestMetadata::new("bedrock", &model, &url, ceiling)?
                    .with_thinking(None, Some(true)),
            )?;
        }
        // A remote credential is fetched (or served from cache) before the
        // retried closure, which then only signs.
        let auth = self.auth.ready().await?;
        let build = || {
            let date = super::aws_date::amz_date_from_unix((self.clock)());
            let builder = self.client.post(parsed.clone()).body(bytes.clone());
            auth.apply(builder, &parsed, &self.region, &bytes, &date)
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
        Ok(bedrock_stream::parse(
            response,
            cancellation,
            self.settings.idle_timeout,
            self.settings.request_timeout,
            self.settings.stall_timeout,
        ))
    }
}
