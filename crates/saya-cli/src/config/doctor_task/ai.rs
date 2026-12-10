//! The `ai` task's readiness checks: what provider and model are set,
//! whether the provider's key reference resolves, and what endpoint the
//! config names — facts only, never a connection attempt. Failing and
//! warning checks carry an edit hint naming the setting or file, never a
//! secret value.

use saya_types::SecretRef;

use saya_agent::provider_quirk_notes;
use saya_config::{AiProvider, ConfigError, MapSecretResolver, SecretResolver};

use super::super::runtime::RuntimeConfig;
use super::{CheckStatus, TaskReadiness, check, check_hint, ready, user_config_file};

pub(super) fn readiness(runtime: &RuntimeConfig) -> TaskReadiness {
    let resolver = MapSecretResolver::new(runtime.secret_values.clone());
    readiness_with(runtime, &resolver)
}

/// The readiness checks over an injected resolver, so a test can supply an
/// in-memory key store instead of the OS one.
pub(super) fn readiness_with(
    runtime: &RuntimeConfig,
    resolver: &dyn SecretResolver,
) -> TaskReadiness {
    readiness_env(runtime, resolver, &|name| std::env::var(name).ok())
}

/// The readiness checks with the environment as a lookup, which the Bedrock
/// region and credential chain read.
pub(super) fn readiness_env(
    runtime: &RuntimeConfig,
    resolver: &dyn SecretResolver,
    env: &dyn Fn(&str) -> Option<String>,
) -> TaskReadiness {
    let ai = &runtime.resolved.ai;
    let provider = if ai.model.is_empty() {
        check_hint(
            "provider",
            CheckStatus::Fail,
            "no model is configured — set [ai] model",
            format!("Set [ai] model in {}, or pass --model.", user_config_file()),
        )
    } else {
        check(
            "provider",
            CheckStatus::Ok,
            format!(
                "{}, model {}",
                crate::agent::provider::vertex::provider_label(ai),
                ai.model
            ),
        )
    };
    let mut checks = vec![
        provider,
        credentials_check(runtime, resolver, env),
        endpoint_check(runtime, env),
    ];
    checks.extend(quirk_checks(runtime));
    ready("ai", checks)
}

/// One informational `quirk` line per table row that applies to the
/// configured provider, endpoint and model; none when no row applies.
fn quirk_checks(runtime: &RuntimeConfig) -> Vec<super::TaskCheck> {
    let ai = &runtime.resolved.ai;
    // Both OpenAI-style providers go out on the one OpenAI wire protocol.
    let protocol = match ai.provider {
        AiProvider::Openai | AiProvider::OpenaiCompatible => "openai",
        // A Claude model on Vertex goes out on the Anthropic wire.
        AiProvider::Gemini
            if on_vertex(ai) && crate::agent::provider::vertex::is_claude(&ai.model) =>
        {
            "anthropic"
        }
        other => other.as_str(),
    };
    provider_quirk_notes(protocol, ai.base_url.as_deref(), &ai.model)
        .into_iter()
        .map(|note| {
            check(
                "quirk",
                CheckStatus::Ok,
                format!("{}: {} ({})", note.id, note.summary, note.reason),
            )
        })
        .collect()
}

fn on_vertex(ai: &saya_config::ResolvedAi) -> bool {
    ai.preset
        .and_then(saya_config::preset)
        .is_some_and(|row| row.cloud == Some(saya_config::CloudRoute::Vertex))
}

fn credentials_check(
    runtime: &RuntimeConfig,
    resolver: &dyn SecretResolver,
    env: &dyn Fn(&str) -> Option<String>,
) -> super::TaskCheck {
    let ai = &runtime.resolved.ai;
    if let Some(check) = cloud_credentials(ai, resolver, env) {
        return check;
    }
    // Bedrock authenticates through the AWS chain unless a key is stated.
    if ai.provider == AiProvider::Bedrock && ai.api_key.is_none() {
        return match super::super::doctor::bedrock::credentials(ai, env) {
            Ok(source) => check("credentials", CheckStatus::Ok, source),
            Err(reason) => check_hint(
                "credentials",
                CheckStatus::Fail,
                reason,
                format!(
                    "Export AWS credentials, or set [ai] api_key to a Bedrock API key in {}.",
                    user_config_file()
                ),
            ),
        };
    }
    let cloud = matches!(
        ai.provider,
        AiProvider::Openai | AiProvider::Anthropic | AiProvider::Gemini
    );
    let Some(reference) = ai.api_key.as_ref() else {
        return if cloud {
            check_hint(
                "credentials",
                CheckStatus::Fail,
                format!(
                    "no api_key reference configured — requests to {} will be unauthenticated",
                    ai.provider.as_str()
                ),
                format!(
                    "Set [ai] api_key = {{ env = \"NAME\" }} in {} (or export SAYA_AI_API_KEY).",
                    user_config_file()
                ),
            )
        } else {
            check(
                "credentials",
                CheckStatus::Ok,
                format!("no credentials required for {}", ai.provider.as_str()),
            )
        };
    };
    if let SecretRef::Keyring { keyring } = reference {
        return keyring_check(resolver, reference, keyring);
    }
    let (status, detail) = match resolver.resolve(reference) {
        Ok(_) => (
            CheckStatus::Ok,
            format!("api key reference {} resolves", reference.redacted_label()),
        ),
        Err(error) => (
            CheckStatus::Fail,
            format!("{} does not resolve ({error})", reference.redacted_label()),
        ),
    };
    match (status, unresolved_export_hint(reference)) {
        (CheckStatus::Ok, _) | (_, None) => check("credentials", status, detail),
        (status, Some(hint)) => check_hint("credentials", status, detail, hint),
    }
}

/// Vertex AI (Application Default Credentials unless a token is stated) and
/// Azure with Entra ID (a token or a client secret) are not a plain key: the
/// line is the one a switch to the route would give, which names what is
/// missing and never a value. Azure with a key keeps the ordinary check.
fn cloud_credentials(
    ai: &saya_config::ResolvedAi,
    resolver: &dyn SecretResolver,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<super::TaskCheck> {
    let route = ai.preset.and_then(saya_config::preset)?.cloud?;
    let entra =
        ai.cloud.as_ref().and_then(|cloud| cloud.auth) == Some(saya_config::CloudAuth::Entra);
    if route == saya_config::CloudRoute::Azure && !entra {
        return None;
    }
    Some(
        match crate::agent::missing_key::unavailable_with(ai, resolver, env) {
            None => check(
                "credentials",
                CheckStatus::Ok,
                format!("{} credentials are available", route.display()),
            ),
            Some(words) => check_hint(
                "credentials",
                CheckStatus::Fail,
                words,
                format!(
                    "Set what the line names, or run `saya setup {}` again.",
                    ai.preset.unwrap_or_default()
                ),
            ),
        },
    )
}

/// A keyring reference is found, missing, or its store is unavailable — the
/// value itself is read only to know it is non-empty and is never shown.
fn keyring_check(
    resolver: &dyn SecretResolver,
    reference: &SecretRef,
    name: &str,
) -> super::TaskCheck {
    let label = reference.redacted_label();
    match resolver.resolve(reference) {
        Ok(_) => check(
            "credentials",
            CheckStatus::Ok,
            format!("api key reference {label} found in the OS key store"),
        ),
        Err(ConfigError::KeyringUnavailable) => check_hint(
            "credentials",
            CheckStatus::Fail,
            format!("{label}: OS key store unavailable on this host"),
            format!(
                "Use api_key = {{ env = \"NAME\" }} or {{ file = \"PATH\" }} in {} instead.",
                user_config_file()
            ),
        ),
        Err(ConfigError::MissingSecret(_)) => check_hint(
            "credentials",
            CheckStatus::Fail,
            format!("api key reference {label} is missing from the OS key store"),
            format!("Store it with `saya config key set {name}`."),
        ),
        Err(error) => check(
            "credentials",
            CheckStatus::Fail,
            format!("{label} could not be read ({error})"),
        ),
    }
}

/// The edit hint for an unresolved reference: an env reference names the
/// variable to export (and the redacted label); a file reference gets no
/// hint — "export" would be wrong advice and the label alone already says
/// what failed.
fn unresolved_export_hint(reference: &SecretRef) -> Option<String> {
    match reference {
        SecretRef::Env { env } => Some(format!(
            "Export {env} in your shell or --env-file; the reference is {}.",
            reference.redacted_label()
        )),
        SecretRef::File { .. } | SecretRef::Keyring { .. } => None,
    }
}

fn endpoint_check(
    runtime: &RuntimeConfig,
    env: &dyn Fn(&str) -> Option<String>,
) -> super::TaskCheck {
    let ai = &runtime.resolved.ai;
    if ai.provider == AiProvider::Bedrock && ai.base_url.is_none() {
        return match super::super::doctor::bedrock::endpoint(ai, env) {
            Some(host) => check(
                "endpoint",
                CheckStatus::Ok,
                format!("configured endpoint: {host}:443"),
            ),
            None => check_hint(
                "endpoint",
                CheckStatus::Warn,
                "configured endpoint: none — no AWS region is set",
                format!(
                    "Set [ai.cloud] region in {} (or export AWS_REGION).",
                    user_config_file()
                ),
            ),
        };
    }
    if on_vertex(ai) {
        return vertex_endpoint_check(ai);
    }
    match super::super::doctor::provider_endpoint(ai.provider, ai.base_url.as_deref()) {
        Some((host, port)) => check(
            "endpoint",
            CheckStatus::Ok,
            format!("configured endpoint: {host}:{port}"),
        ),
        None if ai.base_url.is_some() => check_hint(
            "endpoint",
            CheckStatus::Warn,
            "configured endpoint: none — the configured base_url could not be parsed",
            format!("Set [ai] base_url in {}.", user_config_file()),
        ),
        None => check_hint(
            "endpoint",
            CheckStatus::Warn,
            "configured endpoint: none",
            format!("Set [ai] base_url in {}.", user_config_file()),
        ),
    }
}

/// The host the Vertex route really contacts, as the provider builds it:
/// region-aware, with a stated `base_url` replacing only the host.
fn vertex_endpoint_check(ai: &saya_config::ResolvedAi) -> super::TaskCheck {
    match super::super::doctor::vertex_endpoint(ai) {
        Some((host, port)) => check(
            "endpoint",
            CheckStatus::Ok,
            format!("configured endpoint: {host}:{port}"),
        ),
        None => check_hint(
            "endpoint",
            CheckStatus::Warn,
            "configured endpoint: none — no ai.cloud.location is set",
            format!("Set [ai.cloud] location in {}.", user_config_file()),
        ),
    }
}
