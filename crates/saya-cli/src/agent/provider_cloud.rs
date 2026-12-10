//! Cloud-route providers. `build` hands a config whose preset names a cloud
//! route here; every credential is resolved from its reference at this point
//! and moves straight into the request auth, never into settings or logs.

use saya_agent::{
    ChatProvider, EntraClientCredentials, OpenAiCompatibleProvider, OpenAiResponsesProvider,
    ProviderError, ProviderSettings, RequestAuth, Secret, UrlStyle,
};
use saya_config::{CloudAuth, CloudRoute, OpenAiApi, ResolvedAi, ResolvedCloud, SecretResolver};
use std::sync::Arc;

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
    env: &dyn Fn(&str) -> Option<String>,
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
        CloudRoute::Vertex => super::vertex::build(config, resolver, settings, env),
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
        CloudAuth::Entra => entra(&cloud, resolver)?,
        other => {
            // `problems` refuses these first; this keeps the match total.
            return Err(ProviderError::configuration(format!(
                "auth = \"{}\" is not an Azure OpenAI setting",
                other.as_str()
            )));
        }
    };
    let settings = settings.with_url_style(UrlStyle::Azure {
        api_version: cloud.api_version,
    });
    // Same URL style and credential on both APIs; only the wire differs.
    Ok(match config.api {
        OpenAiApi::Chat => Box::new(OpenAiCompatibleProvider::with_auth(settings, Some(auth))?),
        OpenAiApi::Responses => Box::new(OpenAiResponsesProvider::with_auth(settings, Some(auth))?),
    })
}

/// Entra ID: a ready token when `credentials` names one, else the
/// client-credentials grant, whose token the request auth fetches, caches and
/// refreshes. The secrets are resolved here and handed on, never kept.
fn entra(
    cloud: &ResolvedCloud,
    resolver: &dyn SecretResolver,
) -> Result<RequestAuth, ProviderError> {
    const UNAVAILABLE: &str = "Entra credential unavailable";
    let unavailable = |_| ProviderError::configuration(UNAVAILABLE);
    if let Some(reference) = cloud.credentials.as_ref() {
        let token = resolver.resolve(reference).map_err(unavailable)?;
        return Ok(RequestAuth::bearer(token.expose()));
    }
    let (Some(tenant), Some(client), Some(reference)) = (
        cloud.tenant_id.as_deref(),
        cloud.client_id.as_deref(),
        cloud.client_secret.as_ref(),
    ) else {
        return Err(ProviderError::configuration(
            "auth = \"entra\" needs ai.cloud.credentials or tenant_id, client_id and client_secret",
        ));
    };
    let secret = resolver.resolve(reference).map_err(unavailable)?;
    let source = EntraClientCredentials::new(
        cloud.authority_host.as_deref(),
        tenant,
        client,
        Secret::new(secret.expose()),
        cloud.scope.as_deref(),
    )?;
    Ok(RequestAuth::token(Arc::new(source)))
}
