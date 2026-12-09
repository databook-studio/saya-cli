//! The Bedrock provider, built from `[ai]` and `[ai.cloud]`. The region and
//! the AWS credential chain are read here, through an injected environment
//! lookup, and only because Bedrock is the provider chosen; every credential
//! moves straight into the request auth and is never kept in settings.

use saya_agent::{
    BedrockAuth, BedrockProvider, ChatProvider, ProviderError, ProviderSettings, bedrock_region,
};
use saya_config::{CloudAuth, ResolvedAi, SecretResolver};

pub(super) fn build(
    config: &ResolvedAi,
    resolver: &dyn SecretResolver,
    settings: ProviderSettings,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Box<dyn ChatProvider>, ProviderError> {
    let cloud = config.cloud.clone().unwrap_or_default();
    let (region, _) = bedrock_region(cloud.region.as_deref(), env)?;
    let auth = match cloud.auth.unwrap_or(CloudAuth::Aws) {
        CloudAuth::Aws => match bearer(config, resolver)? {
            Some(auth) => auth,
            None => BedrockAuth::from_environment(cloud.profile.as_deref(), env)?.0,
        },
        CloudAuth::Key => bearer(config, resolver)?.ok_or_else(|| {
            ProviderError::configuration(
                "auth = \"key\" needs [ai] api_key, a Bedrock API key reference",
            )
        })?,
        other => {
            return Err(ProviderError::configuration(format!(
                "auth = \"{}\" is not a Bedrock setting; use \"aws\" or \"key\"",
                other.as_str()
            )));
        }
    };
    Ok(Box::new(BedrockProvider::new(settings, &region, auth)?))
}

/// The Bedrock API key the `api_key` reference names, as a bearer credential.
fn bearer(
    config: &ResolvedAi,
    resolver: &dyn SecretResolver,
) -> Result<Option<BedrockAuth>, ProviderError> {
    let Some(reference) = config.api_key.as_ref() else {
        return Ok(None);
    };
    let key = resolver
        .resolve(reference)
        .map_err(|_| ProviderError::configuration("API key unavailable"))?;
    BedrockAuth::bearer(key.expose()).map(Some)
}
