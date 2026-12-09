//! Cloud-route providers. `build` hands a config whose preset names a cloud
//! route here; every credential is resolved from its reference at this point
//! and moves straight into the request auth, never into settings or logs.

use saya_agent::{
    ChatProvider, OpenAiCompatibleProvider, ProviderError, ProviderSettings, RequestAuth, UrlStyle,
};
use saya_config::{CloudAuth, CloudRoute, ResolvedAi, SecretResolver};

/// The route the configured preset names, when it names one.
pub(super) fn route_of(config: &ResolvedAi) -> Option<CloudRoute> {
    config
        .preset
        .and_then(saya_config::preset)
        .and_then(|row| row.cloud)
}

pub(super) fn build(
    route: CloudRoute,
    config: &ResolvedAi,
    resolver: &dyn SecretResolver,
    settings: ProviderSettings,
) -> Result<Box<dyn ChatProvider>, ProviderError> {
    // Doctor's list of what is missing, as the error: names settings only.
    if let Some(problem) = route
        .problems(config.base_url.as_deref(), config.cloud.as_ref())
        .into_iter()
        .next()
    {
        return Err(ProviderError::configuration(problem));
    }
    match route {
        CloudRoute::Azure => azure(config, resolver, settings),
    }
}

fn azure(
    config: &ResolvedAi,
    resolver: &dyn SecretResolver,
    settings: ProviderSettings,
) -> Result<Box<dyn ChatProvider>, ProviderError> {
    let cloud = config.cloud.clone().unwrap_or_default();
    let auth = match cloud.auth.unwrap_or(CloudAuth::Key) {
        CloudAuth::Key => {
            let key = config
                .api_key
                .as_ref()
                .map(|reference| resolver.resolve(reference))
                .transpose()
                .map_err(|_| ProviderError::configuration("API key unavailable"))?
                .ok_or_else(|| ProviderError::configuration("API key unavailable"))?;
            RequestAuth::header("api-key", key.expose())
        }
        _ => {
            return Err(ProviderError::configuration(
                "Microsoft Entra ID sign-in is not available yet",
            ));
        }
    };
    let settings = settings.with_url_style(UrlStyle::Azure {
        api_version: cloud.api_version,
    });
    Ok(Box::new(OpenAiCompatibleProvider::with_auth(
        settings,
        Some(auth),
    )?))
}
