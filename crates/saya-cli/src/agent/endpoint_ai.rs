//! The AI settings a named endpoint runs with: the one place a
//! `[[ai.endpoints]]` entry becomes a [`ResolvedAi`], so a phase switch, the
//! side role, the doctor and the usability check cannot disagree about what an
//! endpoint is.

use saya_config::{ResolvedAi, ResolvedEndpoint};

/// `base` with `endpoint`'s route and model on it: the provider, preset, base
/// URL, key reference, protocol and model are the endpoint's own; every other
/// setting (timeouts, budgets, retry) is `base`'s, as for a run endpoint.
///
/// What the user declared about `[ai]`'s own model (its window, image support,
/// prices) and the route-bound settings (a cloud route, the small model) do not
/// follow the endpoint to a model or route they were not stated for.
pub(crate) fn endpoint_ai(base: &ResolvedAi, endpoint: &ResolvedEndpoint) -> ResolvedAi {
    let mut ai = base.clone();
    let moved_route = endpoint.provider != base.provider
        || endpoint.preset != base.preset
        || endpoint.base_url != base.base_url;
    ai.provider = endpoint.provider;
    ai.preset = endpoint.preset;
    ai.model = endpoint.model.clone();
    ai.base_url = endpoint.base_url.clone();
    ai.api_key = endpoint.api_key.clone();
    ai.api = endpoint.api;
    if moved_route {
        ai.cloud = None;
        ai.small_model = None;
    }
    if moved_route || endpoint.model != base.model {
        ai.context_window_tokens = None;
        ai.accepts_images = None;
        ai.prices = saya_config::PriceOverrides::default();
    }
    ai
}

#[cfg(test)]
#[path = "endpoint_ai_tests.rs"]
mod tests;
