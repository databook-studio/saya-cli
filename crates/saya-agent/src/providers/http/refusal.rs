//! What a refused request is said to be: the status code and a hint, never the
//! response body, which may echo account details.

use std::time::Duration;

use futures_util::StreamExt;
use reqwest::{Response, StatusCode};

use crate::CancellationToken;

/// The most of a refusal's body read to tell why.
const MAX_BODY: usize = 16 * 1024;
/// The longest that read may take.
const BODY_TIMEOUT: Duration = Duration::from_secs(5);
/// How providers word a request that no longer fits the model.
const OVERFLOW: [&str; 4] = [
    "context_length_exceeded",
    "maximum context length",
    "prompt is too long",
    "context window",
];

/// Whether a refusal's body says the request is longer than the model takes.
/// The body is only looked at, never kept or quoted.
pub(super) async fn context_overflow(response: Response, cancellation: &CancellationToken) -> bool {
    let read = async {
        let mut body = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(Ok(chunk)) = stream.next().await {
            let room = MAX_BODY.saturating_sub(body.len());
            body.extend_from_slice(&chunk[..chunk.len().min(room)]);
            if body.len() == MAX_BODY {
                break;
            }
        }
        body
    };
    let body = tokio::select! {
        _ = cancellation.cancelled() => return false,
        body = tokio::time::timeout(BODY_TIMEOUT, read) => body.unwrap_or_default(),
    };
    let body = String::from_utf8_lossy(&body).to_ascii_lowercase();
    OVERFLOW.iter().any(|words| body.contains(words))
}

/// Turns a provider's status code into a redacted but *diagnosable* message:
/// the code plus the fix a user can act on, never the response body (which
/// may echo account details).
pub(super) fn describe(status: StatusCode) -> String {
    let code = status.as_u16();
    let hint = match code {
        401 | 403 => "authentication failed — check the API key configured for this provider",
        402 => "the provider requires payment or quota for this request",
        404 => "endpoint or model not found — check the configured model and base_url",
        413 => "request too large — shorten the prompt or clear context",
        400 => "request rejected by the provider — check the model name and parameters",
        _ => "provider rejected the request",
    };
    format!("HTTP {code}: {hint}")
}
