//! How a Bedrock response ends badly: a stop reason that is not a normal end
//! and an exception frame. Both become typed errors that never echo what the
//! server said, because those texts can carry account details.

use crate::ProviderError;

/// Ok for a normal stop; a typed error for a cap or a refusal.
pub(super) fn check_stop(
    reason: &str,
    text: String,
    partial_tools: Vec<String>,
) -> Result<(), ProviderError> {
    let refused = |message: &str| Err(ProviderError::Request(message.into()));
    match reason {
        "end_turn" | "stop_sequence" | "tool_use" => Ok(()),
        "max_tokens" => Err(ProviderError::output_truncated(text, partial_tools)),
        "guardrail_intervened" => refused("the response was stopped by a Bedrock guardrail"),
        "content_filtered" => refused("the response was stopped by the model's content filter"),
        "model_context_window_exceeded" => {
            refused("the request is larger than the model's context window")
        }
        _ => refused("the model stopped for a reason Saya does not recognise"),
    }
}

/// An exception frame as a typed error. Only the exception's type name from
/// the known list is shown: the message can echo account details.
pub(super) fn exception_error(kind: Option<&str>) -> ProviderError {
    const TRANSIENT: [&str; 5] = [
        "throttlingException",
        "serviceUnavailableException",
        "internalServerException",
        "modelTimeoutException",
        "modelStreamErrorException",
    ];
    match kind {
        Some(kind) if TRANSIENT.contains(&kind) => {
            ProviderError::Unavailable(format!("Bedrock reported {kind}"))
        }
        Some("validationException") => {
            ProviderError::Request("Bedrock rejected the request (validationException)".into())
        }
        _ => ProviderError::Request("Bedrock stream error".into()),
    }
}
