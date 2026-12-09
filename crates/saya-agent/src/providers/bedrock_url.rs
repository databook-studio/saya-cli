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

/// The region to use and the setting it came from: `[ai.cloud] region`, else
/// `AWS_REGION`, else `AWS_DEFAULT_REGION`. Never guessed: a request to the
/// wrong region is a different bill and a different data residency.
pub fn bedrock_region(
    configured: Option<&str>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<(String, &'static str), ProviderError> {
    let stated = configured
        .map(|region| (region.to_owned(), "ai.cloud.region"))
        .into_iter()
        .chain(
            ["AWS_REGION", "AWS_DEFAULT_REGION"]
                .into_iter()
                .filter_map(|name| Some((env(name)?, name)))
                .filter(|(region, _)| !region.trim().is_empty()),
        )
        .next();
    let Some((region, source)) = stated else {
        return Err(ProviderError::configuration(
            "no AWS region: set ai.cloud.region (or AWS_REGION), such as us-east-1",
        ));
    };
    let region = region.trim().to_owned();
    validate_region(&region)?;
    Ok((region, source))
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
        Some(base) if base.contains(['?', '#']) => {
            return Err(ProviderError::configuration(
                "the Bedrock base_url must not carry a query or a fragment",
            ));
        }
        Some(base) => base.trim_end_matches('/').to_owned(),
        None => format!("https://bedrock-runtime.{region}.amazonaws.com"),
    };
    Ok(format!(
        "{root}/model/{}/converse-stream",
        encode_component(model)
    ))
}
