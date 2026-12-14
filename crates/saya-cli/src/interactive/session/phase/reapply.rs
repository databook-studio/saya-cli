//! `/reload` and the roles: a phase that was following its configured role is
//! moved to the role the new configuration names; a phase the user moved by
//! hand is left where they put it.

use saya_config::{ResolvedConfig, SecretResolver};

use super::switch::{configured, has_roles, land, live_slot};
use super::{Phase, PhaseSwitch, Slot};
use crate::interactive::session::state::SessionState;

/// Where the session runs now (for comparing across a reload).
pub(crate) fn live(state: &SessionState) -> Slot {
    live_slot(state)
}

/// Whether the session's active phase is on the role `resolved` configures for
/// it, rather than somewhere the user moved it. Read before a reload re-seeds
/// the state.
pub(crate) fn follows_role(state: &SessionState, resolved: &ResolvedConfig) -> bool {
    state.phase.overridden(state.phase.active).is_none()
        && live_slot(state) == configured(resolved, state.phase.active)
}

/// Puts a phase that `follows_role` (read against the old configuration) on
/// the role `new` names. `None` when nothing moved: the user's own choice, no
/// roles on either side, or the same route and model as before.
pub(crate) fn reapply(
    state: &mut SessionState,
    was_following: bool,
    had_roles: bool,
    new: &ResolvedConfig,
    resolver: &dyn SecretResolver,
    before: &Slot,
) -> Option<PhaseSwitch> {
    if !was_following || !(had_roles || has_roles(new)) {
        return None;
    }
    let phase: Phase = state.phase.active;
    let switch = land(state, phase, new, resolver);
    (switch.problem.is_some() || live_slot(state) != *before).then_some(switch)
}
