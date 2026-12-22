//! Entering a phase: record what the user chose in the one being left, then
//! put the state on the entered phase's endpoint (or the user's choice for it).

use saya_config::{ORCHESTRATOR_ROLE, ResolvedConfig, ResolvedEndpoint, SecretResolver};

use super::{Phase, PhaseSwitch, Slot};
use crate::interactive::session::state::SessionState;

/// Whether `[ai.roles]` names a plan or build endpoint: with neither, phases
/// are bookkeeping nobody asked for and nothing here moves.
pub(super) fn has_roles(resolved: &ResolvedConfig) -> bool {
    resolved.roles.plan.is_some() || resolved.roles.build.is_some()
}

/// Whether phases move anything: a configured role, or a phase the user chose
/// an endpoint for this session.
fn engaged(state: &SessionState, resolved: &ResolvedConfig) -> bool {
    has_roles(resolved) || state.phase.plan.is_some() || state.phase.build.is_some()
}

fn endpoint_slot(endpoint: &ResolvedEndpoint) -> Slot {
    Slot {
        profile: Some(endpoint.name.clone()),
        provider: endpoint.provider.as_str().to_owned(),
        preset: endpoint.preset.map(str::to_owned),
        endpoint: endpoint.base_url.clone(),
        model: endpoint.model.clone(),
    }
}

/// The `[ai]` block as a slot: what a phase with no role runs on.
fn ai_slot(resolved: &ResolvedConfig) -> Slot {
    Slot {
        profile: None,
        provider: resolved.ai.provider.as_str().to_owned(),
        preset: resolved.ai.preset.map(str::to_owned),
        endpoint: resolved.ai.base_url.clone(),
        model: resolved.ai.model.clone(),
    }
}

/// Where `phase` runs when the user has not moved it.
pub(super) fn configured(resolved: &ResolvedConfig, phase: Phase) -> Slot {
    resolved
        .roles
        .get(phase.role())
        .and_then(|name| resolved.endpoints.get(name))
        .map_or_else(|| ai_slot(resolved), endpoint_slot)
}

/// Where the session is running now.
pub(super) fn live_slot(state: &SessionState) -> Slot {
    Slot {
        profile: state
            .phase
            .live
            .as_ref()
            .map(|endpoint| endpoint.name.clone()),
        provider: state.provider.clone(),
        preset: state.provider_preset.clone(),
        endpoint: state.provider_endpoint.clone(),
        model: state.model.clone(),
    }
}

/// Why `endpoint` cannot serve, in one line without a key; `None` when it can.
pub(crate) fn unusable(
    resolved: &ResolvedConfig,
    resolver: &dyn SecretResolver,
    endpoint: &ResolvedEndpoint,
) -> Option<String> {
    let ai = crate::agent::endpoint_ai::endpoint_ai(&resolved.ai, endpoint);
    crate::agent::missing_key::unavailable(&ai, resolver)
}

/// [`unusable`] for a slot (a slot with no endpoint is `[ai]`, which launch
/// already vouches for).
fn problem(
    resolved: &ResolvedConfig,
    resolver: &dyn SecretResolver,
    slot: &Slot,
) -> Option<String> {
    let endpoint = resolved.endpoints.get(slot.profile.as_deref()?)?;
    unusable(resolved, resolver, endpoint)
}

fn apply(state: &mut SessionState, resolved: &ResolvedConfig, slot: &Slot) {
    state.provider = slot.provider.clone();
    state.provider_preset = slot.preset.clone();
    state.provider_endpoint = slot.endpoint.clone();
    state.provider_endpoint_bound = true;
    state.model = slot.model.clone();
    state.phase.live = slot
        .profile
        .as_deref()
        .and_then(|name| resolved.endpoints.get(name))
        .cloned();
}

pub(super) fn land(
    state: &mut SessionState,
    phase: Phase,
    resolved: &ResolvedConfig,
    resolver: &dyn SecretResolver,
) -> PhaseSwitch {
    let target = state
        .phase
        .overridden(phase)
        .cloned()
        .unwrap_or_else(|| configured(resolved, phase));
    state.phase.active = phase;
    let problem = problem(resolved, resolver, &target);
    state.phase.unserved = problem.is_some();
    if problem.is_none() {
        apply(state, resolved, &target);
    }
    PhaseSwitch {
        phase,
        profile: state
            .phase
            .live
            .as_ref()
            .map(|endpoint| endpoint.name.clone()),
        provider: state.provider.clone(),
        model: state.model.clone(),
        problem,
    }
}

/// Opens the session on `phase`: applies its configured endpoint without
/// recording anything for the phase it came from. `None` when that phase names
/// no role (the session stays as launch left it).
pub(crate) fn open(
    state: &mut SessionState,
    phase: Phase,
    resolved: &ResolvedConfig,
    resolver: &dyn SecretResolver,
) -> Option<PhaseSwitch> {
    if !has_roles(resolved) {
        return None;
    }
    state.phase.plan = None;
    state.phase.build = None;
    let named = resolved.roles.get(phase.role()).is_some();
    let switch = land(state, phase, resolved, resolver);
    named.then_some(switch)
}

/// Moves the session to `phase` (a mode switch). `None` when nothing changes:
/// the phase is the active one, or no plan/build role is configured.
pub(crate) fn enter(
    state: &mut SessionState,
    phase: Phase,
    resolved: &ResolvedConfig,
    resolver: &dyn SecretResolver,
) -> Option<PhaseSwitch> {
    if !engaged(state, resolved) || state.phase.active == phase {
        return None;
    }
    let leaving = state.phase.active;
    if !state.phase.unserved {
        // What the user moved the phase to (a model, an endpoint) is theirs
        // for this session: kept for that phase, never written anywhere.
        let live = live_slot(state);
        let kept = (live != configured(resolved, leaving)).then_some(live);
        state.phase.set_override(leaving, kept);
    }
    Some(land(state, phase, resolved, resolver))
}

/// Re-binds the endpoint a resumed state's route belongs to, so the key of that
/// endpoint — not `[ai]`'s — follows the route.
pub(crate) fn rebind(state: &mut SessionState, resolved: &ResolvedConfig) {
    if state.phase.live.is_some() || !has_roles(resolved) || state.provider_endpoint.is_none() {
        return;
    }
    let found = resolved.endpoints.values().find(|endpoint| {
        endpoint.name != ORCHESTRATOR_ROLE
            && endpoint.provider.as_str() == state.provider
            && endpoint.preset.map(str::to_owned) == state.provider_preset
            && endpoint.base_url == state.provider_endpoint
    });
    state.phase.live = found.cloned();
}

/// The user's own choice for `phase` (`profile` named, or `None` for the
/// configured role again): kept for the session, and put on the state at once
/// when `phase` is the one in force.
pub(crate) fn choose(
    state: &mut SessionState,
    phase: Phase,
    profile: Option<&ResolvedEndpoint>,
    resolved: &ResolvedConfig,
) {
    let slot = profile
        .map(endpoint_slot)
        .filter(|slot| *slot != configured(resolved, phase));
    state.phase.set_override(phase, slot);
    if state.phase.active == phase && engaged(state, resolved) {
        let target = state
            .phase
            .overridden(phase)
            .cloned()
            .unwrap_or_else(|| configured(resolved, phase));
        state.phase.unserved = false;
        apply(state, resolved, &target);
    }
}

/// The user's own choice of the side endpoint, over `[ai.roles] side`.
pub(crate) fn choose_side(
    state: &mut SessionState,
    profile: Option<&str>,
    resolved: &ResolvedConfig,
) {
    state.phase.side = profile
        .filter(|name| resolved.roles.side.as_deref() != Some(*name))
        .map(str::to_owned);
}

/// A headless run (`-p`) has no session to switch: it runs on the endpoint of
/// the phase it starts in. The one-line problem comes back when that role's
/// endpoint cannot serve, and the run stays on `[ai]`.
pub(crate) fn settle_headless(
    resolved: &mut ResolvedConfig,
    phase: Phase,
    resolver: &dyn SecretResolver,
) -> Option<String> {
    let endpoint = resolved
        .roles
        .get(phase.role())
        .and_then(|name| resolved.endpoints.get(name))?
        .clone();
    if let Some(problem) = unusable(resolved, resolver, &endpoint) {
        return Some(problem);
    }
    resolved.ai = crate::agent::endpoint_ai::endpoint_ai(&resolved.ai, &endpoint);
    // The run's own endpoint (what its budgets and receipts read) is the one
    // the phase names.
    resolved.endpoints.insert(
        ORCHESTRATOR_ROLE.to_owned(),
        ResolvedEndpoint {
            name: ORCHESTRATOR_ROLE.to_owned(),
            ..endpoint
        },
    );
    None
}

/// The one sentence `/escalate` and `_saya/session/escalate` refuse with when
/// no escalate role is configured.
pub(crate) const NO_ESCALATE_ROLE: &str = "no escalate role is configured: set [ai.roles] escalate";

/// `/escalate`: the active phase moves to the escalate role's endpoint for the
/// session (a per-chat choice, resettable like any other). The refusal is one
/// line without a key; nothing moves when it is given.
pub(crate) fn escalate(
    state: &mut SessionState,
    resolved: &ResolvedConfig,
    resolver: &dyn SecretResolver,
) -> Result<PhaseSwitch, String> {
    let endpoint = resolved
        .roles
        .escalate
        .as_deref()
        .and_then(|name| resolved.endpoints.get(name))
        .ok_or_else(|| NO_ESCALATE_ROLE.to_owned())?;
    if let Some(problem) = unusable(resolved, resolver, endpoint) {
        return Err(problem);
    }
    let phase = state.phase.active;
    choose(state, phase, Some(endpoint), resolved);
    Ok(PhaseSwitch {
        phase,
        profile: Some(endpoint.name.clone()),
        provider: state.provider.clone(),
        model: state.model.clone(),
        problem: None,
    })
}
