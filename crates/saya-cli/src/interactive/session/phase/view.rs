//! What the session says about its phases: for each, the endpoint and model it
//! runs on and whether the user moved it off the configured role.

use saya_config::{ResolvedConfig, ResolvedEndpoint};

use super::switch::{configured, live_slot};
use super::{Phase, Slot};
use crate::interactive::session::state::SessionState;

/// One phase's placement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Placement {
    pub(crate) profile: Option<String>,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) overridden: bool,
}

/// The session's phases, as the editor and the status row read them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PhaseView {
    pub(crate) active: Phase,
    pub(crate) plan: Placement,
    pub(crate) build: Placement,
    pub(crate) side: Option<Placement>,
    /// The review role's endpoint: where `/review` runs, when one is named.
    pub(crate) review: Option<Placement>,
}

pub(crate) fn view(state: &SessionState, resolved: &ResolvedConfig) -> PhaseView {
    let active = state.phase.active;
    let place = |phase: Phase| {
        let configured = configured(resolved, phase);
        if phase == active {
            let live = live_slot(state);
            let moved = !state.phase.unserved && live != configured;
            return placement_of(&live, moved);
        }
        match state.phase.overridden(phase) {
            Some(slot) => placement_of(slot, true),
            None => placement_of(&configured, false),
        }
    };
    let side = state
        .phase
        .side
        .as_deref()
        .map(|name| (name, true))
        .or_else(|| resolved.roles.side.as_deref().map(|name| (name, false)))
        .and_then(|(name, moved)| Some(endpoint_placement(resolved.endpoints.get(name)?, moved)));
    let review = resolved
        .roles
        .review
        .as_deref()
        .and_then(|name| Some(endpoint_placement(resolved.endpoints.get(name)?, false)));
    PhaseView {
        active,
        plan: place(Phase::Plan),
        build: place(Phase::Build),
        side,
        review,
    }
}

pub(super) fn placement_of(slot: &Slot, overridden: bool) -> Placement {
    Placement {
        profile: slot.profile.clone(),
        provider: slot.provider.clone(),
        model: slot.model.clone(),
        overridden,
    }
}

pub(super) fn endpoint_placement(endpoint: &ResolvedEndpoint, overridden: bool) -> Placement {
    Placement {
        profile: Some(endpoint.name.clone()),
        provider: endpoint.provider.as_str().to_owned(),
        model: endpoint.model.clone(),
        overridden,
    }
}
