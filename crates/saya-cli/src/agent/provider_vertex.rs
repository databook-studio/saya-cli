//! Google Vertex AI. The credential is, in order: a ready access token (a
//! reference in `[ai.cloud] credentials`, else the conventional token
//! variable), then the Application Default Credentials file (an
//! `authorized_user` refresh token or a `service_account` key), which the
//! request auth exchanges, caches and renews. The file is read here, at build,
//! and so only when Vertex is the chosen provider.

use saya_agent::{
    AnthropicProvider, ChatProvider, GeminiProvider, GoogleCredentials, ProviderError,
    ProviderSettings, RequestAuth, UrlStyle, VertexPublisher,
};
use saya_config::{ResolvedAi, SecretResolver};
use std::path::{Path, PathBuf};

const ADC_FILE_NAME: &str = "application_default_credentials.json";

/// Where the Application Default Credentials file is: the file
/// `GOOGLE_APPLICATION_CREDENTIALS` names, else the gcloud configuration
/// directory (`CLOUDSDK_CONFIG`, `%APPDATA%\gcloud` on Windows, or
/// `~/.config/gcloud`). `None` when there is no home to look under.
pub(crate) fn adc_path(
    env: &dyn Fn(&str) -> Option<String>,
    home: Option<&Path>,
) -> Option<PathBuf> {
    let stated = |name: &str| env(name).filter(|value| !value.trim().is_empty());
    if let Some(file) = stated("GOOGLE_APPLICATION_CREDENTIALS") {
        return Some(PathBuf::from(file));
    }
    if let Some(dir) = stated("CLOUDSDK_CONFIG") {
        return Some(Path::new(&dir).join(ADC_FILE_NAME));
    }
    if cfg!(windows)
        && let Some(appdata) = stated("APPDATA")
    {
        return Some(Path::new(&appdata).join("gcloud").join(ADC_FILE_NAME));
    }
    home.map(|home| home.join(".config").join("gcloud").join(ADC_FILE_NAME))
}

/// The home directory the lookup names.
pub(crate) fn home_of(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    env("HOME")
        .or_else(|| env("USERPROFILE"))
        .filter(|home| !home.trim().is_empty())
        .map(PathBuf::from)
}

pub(super) fn build(
    config: &ResolvedAi,
    resolver: &dyn SecretResolver,
    settings: ProviderSettings,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Box<dyn ChatProvider>, ProviderError> {
    let cloud = config.cloud.clone().unwrap_or_default();
    let (auth, quota_project) = auth(config, resolver, env)?;
    // The model name selects the publisher: Claude models are Anthropic's
    // wire on the same route, everything else is Gemini's.
    let claude = is_claude(&config.model);
    let settings = settings.with_quota_project(quota_project);
    let settings = settings.with_url_style(UrlStyle::Vertex {
        project: cloud.project.unwrap_or_default(),
        location: cloud.location.unwrap_or_default(),
        publisher: if claude {
            VertexPublisher::Anthropic
        } else {
            VertexPublisher::Google
        },
    });
    if claude {
        Ok(Box::new(AnthropicProvider::with_auth(
            settings,
            Some(auth),
        )?))
    } else {
        Ok(Box::new(GeminiProvider::with_auth(settings, Some(auth))?))
    }
}

/// The provider label users see: a Vertex preset names the wire its model
/// actually goes out on (the same `is_claude` choice that picks the publisher),
/// every other route keeps the config label.
pub(crate) fn provider_label(ai: &ResolvedAi) -> String {
    let on_vertex = ai
        .preset
        .and_then(saya_config::preset)
        .is_some_and(|row| row.cloud == Some(saya_config::CloudRoute::Vertex));
    match (on_vertex, ai.preset) {
        (true, Some(name)) => {
            let wire = if is_claude(&ai.model) {
                "anthropic"
            } else {
                "gemini"
            };
            format!("{name} ({wire})")
        }
        _ => ai.provider_label(),
    }
}

/// Whether a Vertex model id names a Claude model (`claude-sonnet-4@20250514`).
pub(crate) fn is_claude(model: &str) -> bool {
    model
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("claude-"))
}

fn auth(
    config: &ResolvedAi,
    resolver: &dyn SecretResolver,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<(RequestAuth, Option<String>), ProviderError> {
    let cloud = config.cloud.clone().unwrap_or_default();
    if let Some(reference) = cloud.credentials.as_ref() {
        let token = resolver
            .resolve(reference)
            .map_err(|_| ProviderError::configuration("Vertex AI credential unavailable"))?;
        return Ok((RequestAuth::bearer(token.expose()), None));
    }
    // The conventional token variable: unset is not an error, it means the
    // Application Default Credentials file is next.
    if let Some(token) = config
        .api_key
        .as_ref()
        .and_then(|reference| resolver.resolve(reference).ok())
    {
        return Ok((RequestAuth::bearer(token.expose()), None));
    }
    let home = home_of(env);
    let Some(path) = adc_path(env, home.as_deref()) else {
        return Err(no_credentials());
    };
    let source =
        GoogleCredentials::from_file(&path, cloud.authority_host.as_deref()).map_err(|error| {
            match error {
                ProviderError::Configuration(text) if !text.contains("gcloud") => {
                    ProviderError::Configuration(format!(
                        "{text}; run `gcloud auth application-default login` or set \
                     ai.cloud.credentials"
                    ))
                }
                other => other,
            }
        })?;
    let quota = source.quota_project().map(str::to_owned);
    Ok((RequestAuth::token(source.token_source()), quota))
}

fn no_credentials() -> ProviderError {
    ProviderError::configuration(
        "no Google credentials: set ai.cloud.credentials to an access token, or run \
         `gcloud auth application-default login`",
    )
}
