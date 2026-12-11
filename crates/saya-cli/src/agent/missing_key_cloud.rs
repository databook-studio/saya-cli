//! What a cloud route lacks, in words: the setting or the credential source
//! that is missing, never a value. Presence is checked the way the provider
//! build reads it (the same chain, the same files), so the line a person reads
//! before a switch is the line the build would fail with.

use saya_agent::{BedrockCredentialStatus, bedrock_credential_status, bedrock_region};
use saya_config::{
    AiProvider, CloudAuth, CloudRoute, ConfigError, ResolvedAi, SecretRef, SecretResolver,
};

type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// `Some(answer)` when `ai` is a cloud route that decides for itself (the
/// answer is `None` when its credentials are all there); `None` when the route
/// uses an ordinary key, so the generic words apply.
pub(super) fn unavailable(
    ai: &ResolvedAi,
    resolver: &dyn SecretResolver,
    env: Env<'_>,
) -> Option<Option<String>> {
    if ai.provider == AiProvider::Bedrock {
        return Some(bedrock(ai, resolver, env));
    }
    match ai.preset.and_then(saya_config::preset)?.cloud? {
        CloudRoute::Azure => azure(ai, resolver),
        CloudRoute::Vertex => Some(vertex(ai, resolver, env)),
    }
}

/// Why `reference` cannot be read, as `what: how to supply it`.
fn reference_words(
    what: &str,
    reference: &SecretRef,
    resolver: &dyn SecretResolver,
) -> Option<String> {
    let error = resolver.resolve(reference).err()?;
    Some(match (error, reference) {
        (ConfigError::MissingSecret(_), SecretRef::Env { env }) => format!("{what}: set {env}"),
        (ConfigError::MissingSecret(_), SecretRef::Keyring { keyring }) => {
            format!("{what}: the key store has no entry {keyring}")
        }
        (ConfigError::MissingSecret(_), SecretRef::File { .. }) => {
            format!("{what}: its file is missing or empty")
        }
        (other, _) => format!("{what} could not be read: {other}"),
    })
}

fn bedrock(ai: &ResolvedAi, resolver: &dyn SecretResolver, env: Env<'_>) -> Option<String> {
    let cloud = ai.cloud.clone().unwrap_or_default();
    if bedrock_region(cloud.region.as_deref(), env).is_err() {
        return Some(
            "no AWS region for bedrock: set [ai.cloud] region or AWS_REGION \
             (or run `saya setup bedrock`)"
                .to_owned(),
        );
    }
    let key = ai.api_key.as_ref();
    match cloud.auth.unwrap_or(CloudAuth::Aws) {
        CloudAuth::Key => match key {
            Some(reference) => reference_words("no Bedrock API key", reference, resolver),
            None => Some(
                "no Bedrock API key: auth = \"key\" needs [ai] api_key, a reference such as \
                 { env = \"AWS_BEARER_TOKEN_BEDROCK\" }"
                    .to_owned(),
            ),
        },
        CloudAuth::Aws => {
            // A stated key that resolves is used; otherwise the credential chain.
            if key.is_some_and(|reference| resolver.resolve(reference).is_ok()) {
                return None;
            }
            let error = match bedrock_credential_status(cloud.profile.as_deref(), env) {
                BedrockCredentialStatus::Found(_) => return None,
                BedrockCredentialStatus::InstanceMetadata => None,
                BedrockCredentialStatus::Missing(error) => Some(error),
            };
            Some(match error {
                Some(error) if !error.starts_with("no AWS credentials found") => {
                    format!("bedrock: {error}")
                }
                _ => "no AWS credentials found for bedrock: set AWS_PROFILE (or [ai.cloud] profile), \
                      AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY, AWS_BEARER_TOKEN_BEDROCK, or a \
                      container credentials endpoint (or run `saya setup bedrock`). Instance \
                      metadata is tried when a request is sent, unless AWS_EC2_METADATA_DISABLED=true"
                    .to_owned(),
            })
        }
        other => Some(format!(
            "auth = \"{}\" is not a Bedrock setting; use \"aws\" or \"key\"",
            other.as_str()
        )),
    }
}

fn azure(ai: &ResolvedAi, resolver: &dyn SecretResolver) -> Option<Option<String>> {
    let problem = CloudRoute::Azure
        .problems(ai.base_url.as_deref(), ai.cloud.as_ref())
        .into_iter()
        .next();
    if problem.is_some() {
        return Some(problem);
    }
    let cloud = ai.cloud.clone().unwrap_or_default();
    if cloud.auth != Some(CloudAuth::Entra) {
        // Key auth is ready only with a key reference the provider build can
        // resolve. A stated reference is read by the ordinary key words; none
        // stated names the conventional variable, as the build would fail.
        if ai.api_key.is_some() {
            return None;
        }
        let variable = ai
            .preset
            .and_then(saya_config::preset)
            .map_or("AZURE_OPENAI_API_KEY", |row| row.key_env);
        return Some(Some(format!(
            "no API key for azure: set {variable} (or [ai] api_key to a reference)"
        )));
    }
    let (what, reference) = match (&cloud.credentials, &cloud.client_secret) {
        (Some(token), _) => ("no Entra access token for azure", token),
        (None, Some(secret)) => ("no Entra client secret for azure", secret),
        (None, None) => return Some(None),
    };
    Some(reference_words(what, reference, resolver))
}

fn vertex(ai: &ResolvedAi, resolver: &dyn SecretResolver, env: Env<'_>) -> Option<String> {
    let problem = CloudRoute::Vertex.problems(ai.base_url.as_deref(), ai.cloud.as_ref());
    if let Some(problem) = problem.into_iter().next() {
        return Some(problem);
    }
    let cloud = ai.cloud.clone().unwrap_or_default();
    if let Some(token) = cloud.credentials.as_ref() {
        return reference_words("no Vertex AI access token", token, resolver);
    }
    // The conventional token variable, when it is set, is used before the file.
    if ai
        .api_key
        .as_ref()
        .is_some_and(|key| resolver.resolve(key).is_ok())
    {
        return None;
    }
    let home = crate::agent::provider::vertex::home_of(env);
    let file = crate::agent::provider::vertex::adc_path(env, home.as_deref());
    if file.is_some_and(|path| path.is_file()) {
        return None;
    }
    Some(
        "no Google credentials found for vertex: run `gcloud auth application-default login`, \
         or set GOOGLE_OAUTH_ACCESS_TOKEN (or [ai.cloud] credentials)"
            .to_owned(),
    )
}
