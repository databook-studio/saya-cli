//! Which OpenAI request protocol a route speaks, and where the default comes from.
//!
//! Chat completions is the default for every route. The one exception is a
//! model that has no chat-completions endpoint at all, reached over the native
//! OpenAI route: it can only be served over the Responses API. Gateways stay on
//! chat unless the operator says `api = "responses"`, because many do not
//! implement the endpoint.

use crate::{AiProvider, ConfigError, OpenAiApi};

/// Model-name prefixes the native OpenAI route serves over Responses only.
// VERIFY: re-check this list against the provider's model documentation.
const RESPONSES_ONLY_PREFIXES: &[&str] = &["gpt-5-codex", "codex-", "o1-pro", "o3-pro"];

/// The native OpenAI host; only a base URL on it counts as the native route.
const NATIVE_HOST_PREFIX: &str = "https://api.openai.com/";

fn is_native_route(base_url: Option<&str>) -> bool {
    match base_url {
        None => true,
        Some(url) => {
            let url = url.trim();
            url.eq_ignore_ascii_case(NATIVE_HOST_PREFIX.trim_end_matches('/'))
                || url
                    .get(..NATIVE_HOST_PREFIX.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(NATIVE_HOST_PREFIX))
        }
    }
}

/// The API an unset `api` key resolves to.
pub(crate) fn default_api(provider: AiProvider, base_url: Option<&str>, model: &str) -> OpenAiApi {
    let speaks_openai = matches!(provider, AiProvider::Openai | AiProvider::OpenaiCompatible);
    let responses_only = RESPONSES_ONLY_PREFIXES
        .iter()
        .any(|prefix| model.starts_with(prefix));
    if speaks_openai && responses_only && is_native_route(base_url) {
        OpenAiApi::Responses
    } else {
        OpenAiApi::Chat
    }
}

/// The API a per-prompt override (`/model`, `/provider`) leaves a route on. A
/// moved route starts from its own default; on the same route a Responses-only
/// model switches to Responses and anything else keeps the API in use, so an
/// operator's choice survives an ordinary model change.
pub fn api_after_override(
    current: OpenAiApi,
    moved_route: bool,
    provider: AiProvider,
    base_url: Option<&str>,
    model: &str,
) -> OpenAiApi {
    let default = default_api(provider, base_url, model);
    if moved_route || default == OpenAiApi::Responses {
        default
    } else {
        current
    }
}

/// The API a route resolves to: the stated value, else the default. A stated
/// value on a protocol that has only one request API is a typed error.
pub(crate) fn resolve_api(
    field: &'static str,
    provider: AiProvider,
    base_url: Option<&str>,
    model: &str,
    stated: Option<OpenAiApi>,
) -> Result<OpenAiApi, ConfigError> {
    match stated {
        Some(_) if !matches!(provider, AiProvider::Openai | AiProvider::OpenaiCompatible) => {
            Err(ConfigError::ApiNotSupported { field })
        }
        Some(api) => Ok(api),
        None => Ok(default_api(provider, base_url, model)),
    }
}
