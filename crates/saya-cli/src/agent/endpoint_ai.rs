//! The AI settings a named endpoint runs with: the one place a
//! `[[ai.endpoints]]` entry becomes a [`ResolvedAi`], so a phase switch, the
//! side role, the doctor and the usability check cannot disagree about what an
//! endpoint is.

use saya_config::{ResolvedAi, ResolvedConfig, ResolvedEndpoint};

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

/// The settings side requests (a compaction summary, learning) run with when a
/// side endpoint is named — by the session's own choice (`chosen`) or by
/// `[ai.roles] side` — over any provider, with that endpoint's own key. `None`
/// leaves them on `effective`: its small model, else its main model.
///
/// The endpoint's own model is the side model: the small model of the main
/// route does not apply on another route, and the role already says which
/// model to use.
pub(crate) fn side_ai(
    resolved: &ResolvedConfig,
    effective: &ResolvedAi,
    chosen: Option<&str>,
) -> Option<ResolvedAi> {
    let name = chosen.or(resolved.roles.side.as_deref())?;
    let endpoint = resolved.endpoints.get(name)?;
    let mut ai = endpoint_ai(effective, endpoint);
    ai.small_model = None;
    Some(ai)
}

/// The job's `[ai]` as its helpers read it. A helper runs on the job's own
/// route (provider, address, key), so `[ai.roles] side` can serve a helper
/// typed `small` only when its endpoint rides that same route: then `small`
/// is the side endpoint's model. A side role on another route leaves `small`
/// on `[ai] small_model`, as without a side role.
pub(crate) fn helper_ai(resolved: &ResolvedConfig) -> std::borrow::Cow<'_, ResolvedAi> {
    let side = resolved
        .roles
        .side
        .as_deref()
        .and_then(|name| resolved.endpoints.get(name));
    let job = resolved.endpoints.get(saya_config::ORCHESTRATOR_ROLE);
    match (side, job) {
        (Some(side), Some(job))
            if side.provider == job.provider
                && side.preset == job.preset
                && side.base_url == job.base_url
                && side.api_key == job.api_key =>
        {
            let mut ai = resolved.ai.clone();
            ai.small_model = Some(side.model.clone());
            std::borrow::Cow::Owned(ai)
        }
        _ => std::borrow::Cow::Borrowed(&resolved.ai),
    }
}

#[cfg(test)]
#[path = "endpoint_ai_tests.rs"]
mod tests;
