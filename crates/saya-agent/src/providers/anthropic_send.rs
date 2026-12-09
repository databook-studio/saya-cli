//! One establishment of an Anthropic-wire request: headers, credential, retry
//! schedule and deadlines. Split from the provider so a rejected token can be
//! refreshed and the same request sent once more.

use super::{
    anthropic::AnthropicProvider,
    attribution,
    auth::ReadyAuth,
    http::{RetryPolicy, send_stream, send_stream_controlled},
};
use crate::{CancellationToken, ControlledProviderError, PhysicalAttemptControl};

/// What one request says about itself.
pub(super) struct Wire<'a> {
    pub(super) url: &'a str,
    pub(super) body: &'a serde_json::Value,
    /// Adaptive thinking needs its beta header.
    pub(super) adaptive: bool,
    /// Vertex AI carries the API version in the body, not a header.
    pub(super) vertex: bool,
}

impl AnthropicProvider {
    pub(super) async fn send_once(
        &self,
        wire: &Wire<'_>,
        ready: Option<&ReadyAuth>,
        cancellation: &CancellationToken,
        attempts: Option<&mut PhysicalAttemptControl<'_>>,
    ) -> Result<reqwest::Response, ControlledProviderError> {
        let build = || {
            let request = attribution::apply(
                self.client().post(wire.url).json(wire.body),
                self.settings(),
                "anthropic",
            );
            let request = if wire.vertex {
                request
            } else {
                request.header("anthropic-version", "2023-06-01")
            };
            let request = if wire.adaptive {
                request.header("anthropic-beta", "effort-2025-11-24")
            } else {
                request
            };
            match (ready, self.api_key()) {
                (Some(ready), _) => ready.apply(request),
                (None, Some(key)) => request.header("x-api-key", key),
                (None, None) => request,
            }
        };
        let retry = RetryPolicy::new(&self.settings().retry_delays);
        // Establishment may not outlast the total request deadline either.
        let timeout = self.settings().timeout.min(self.settings().request_timeout);
        match attempts {
            Some(control) => {
                send_stream_controlled(build, retry, cancellation, wire.url, timeout, control).await
            }
            None => send_stream(build, retry, cancellation, wire.url, timeout)
                .await
                .map_err(ControlledProviderError::from),
        }
    }
}
