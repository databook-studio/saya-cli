//! Where a Bedrock request goes: the regional runtime host (or an operator's
//! endpoint) and the model id as one encoded path segment.

use super::url_style::encode_component;
use crate::ProviderError;

/// The longest region name accepted; the real ones are under twenty.
const MAX_REGION_BYTES: usize = 32;

/// A region goes into a hostname and a signing scope, so it is held to
/// lowercase letters, digits and hyphens. Never guessed, never echoed.
pub(super) fn validate_region(region: &str) -> Result<(), ProviderError> {
    let valid = !region.is_empty()
        && region.len() <= MAX_REGION_BYTES
        && region
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if valid {
        Ok(())
    } else {
        Err(ProviderError::configuration(
            "the AWS region must be lowercase letters, digits and hyphens, such as us-east-1",
        ))
    }
}

/// The ConverseStream URL. `base` replaces the regional host (a VPC endpoint
/// or a test server) and keeps any path prefix it states. The model id is one
/// path segment, so `:` and `/` in an id or an inference-profile ARN are
/// percent-encoded.
pub(super) fn stream_url(
    base: Option<&str>,
    region: &str,
    model: &str,
) -> Result<String, ProviderError> {
    validate_region(region)?;
    let root = match base.map(str::trim).filter(|base| !base.is_empty()) {
        Some(base) => base.trim_end_matches('/').to_owned(),
        None => format!("https://bedrock-runtime.{region}.amazonaws.com"),
    };
    Ok(format!(
        "{root}/model/{}/converse-stream",
        encode_component(model)
    ))
}
