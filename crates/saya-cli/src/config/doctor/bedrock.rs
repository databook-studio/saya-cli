//! Doctor's Amazon Bedrock section: the region and where each credential
//! comes from, naming the source and never a value. The credential chain is
//! read here (environment, then the shared credentials file for a stated
//! profile) only because Bedrock is the configured provider; the environment
//! is an injected lookup.

use saya_agent::{ProviderError, bedrock_credential_source, bedrock_region};
use saya_config::{AiProvider, CloudAuth, ResolvedAi};

pub(crate) type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// The lines for a Bedrock provider; none for any other.
pub(crate) fn lines(ai: &ResolvedAi, env: Env<'_>) -> Vec<String> {
    if ai.provider != AiProvider::Bedrock {
        return Vec::new();
    }
    let cloud = ai.cloud.clone().unwrap_or_default();
    let auth = cloud.auth.unwrap_or(CloudAuth::Aws);
    let mut head = format!("ai cloud: Amazon Bedrock auth {}", auth.as_str());
    let mut details = Vec::new();
    match bedrock_region(cloud.region.as_deref(), env) {
        Ok((region, source)) => {
            head.push_str(&format!(", region {region} ({source})"));
            if ai.base_url.is_none() {
                details.push(format!("endpoint bedrock-runtime.{region}.amazonaws.com"));
            }
        }
        Err(error) => details.push(reason(&error)),
    }
    if ai.base_url.is_some() {
        details.push("endpoint is the stated ai.base_url".to_owned());
    }
    match auth {
        CloudAuth::Aws | CloudAuth::Key => details.push(match credentials(ai, env) {
            Ok(source) | Err(source) => format!("credentials: {source}"),
        }),
        other => details.push(format!(
            "auth = \"{}\" is not a Bedrock setting; use \"aws\" or \"key\"",
            other.as_str()
        )),
    }
    std::iter::once(head)
        .chain(
            details
                .into_iter()
                .map(|line| format!("  ai cloud: {line}")),
        )
        .collect()
}

/// Where the request's credential comes from, or why there is none. A stated
/// `api_key` reference is a Bedrock API key and ends the search; otherwise the
/// AWS chain is consulted.
pub(crate) fn credentials(ai: &ResolvedAi, env: Env<'_>) -> Result<String, String> {
    let cloud = ai.cloud.clone().unwrap_or_default();
    if let Some(reference) = ai.api_key.as_ref() {
        return Ok(format!(
            "Bedrock API key from {}",
            reference.redacted_label()
        ));
    }
    if cloud.auth == Some(CloudAuth::Key) {
        return Err("auth = \"key\" needs [ai] api_key, a Bedrock API key reference".to_owned());
    }
    bedrock_credential_source(cloud.profile.as_deref(), env)
        .map(|source| format!("AWS credentials from {source}"))
}

/// The regional runtime host the request goes to when no `base_url` is stated
/// and a region is known.
pub(crate) fn endpoint(ai: &ResolvedAi, env: Env<'_>) -> Option<String> {
    if ai.base_url.is_some() {
        return None;
    }
    let cloud = ai.cloud.clone().unwrap_or_default();
    let (region, _) = bedrock_region(cloud.region.as_deref(), env).ok()?;
    Some(format!("bedrock-runtime.{region}.amazonaws.com"))
}

/// A configuration error's own sentence, without the provider prefix.
fn reason(error: &ProviderError) -> String {
    match error {
        ProviderError::Configuration(message) => message.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
#[path = "bedrock_tests.rs"]
mod tests;
