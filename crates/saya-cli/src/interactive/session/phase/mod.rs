//! Models per phase: the session's plan and build phases, each served by the
//! endpoint `[ai.roles]` names, and the per-chat choices that sit over them.
//!
//! One operation behind every front: a mode switch states a phase here, the
//! state's provider/model follow, and the next request is composed from them
//! (`PromptOverrides`). Nothing here writes configuration — a choice made in
//! a phase is the session's, for the session's life.

mod reapply;
mod switch;
mod view;

use saya_config::ResolvedEndpoint;

pub(crate) use reapply::{follows_role, live, reapply};
#[cfg(test)]
pub(crate) use switch::NO_ESCALATE_ROLE;
pub(crate) use switch::{
    choose, choose_side, enter, escalate, open, rebind, settle_headless, unusable,
};
pub(crate) use view::{PhaseView, Placement, view};

/// The two phases a session moves between.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Phase {
    Plan,
    #[default]
    Build,
}

impl Phase {
    pub(crate) fn of(mode: saya_agent::AgentMode) -> Self {
        match mode {
            saya_agent::AgentMode::Plan => Self::Plan,
            saya_agent::AgentMode::Build => Self::Build,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Build => "build",
        }
    }

    /// The role name this phase is served by.
    fn role(self) -> &'static str {
        self.as_str()
    }
}

/// Where a phase runs: the endpoint (by name, when it is one) and the route
/// and model facts the session state carries for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Slot {
    pub(crate) profile: Option<String>,
    pub(crate) provider: String,
    pub(crate) preset: Option<String>,
    pub(crate) endpoint: Option<String>,
    pub(crate) model: String,
}

/// The session's phase bookkeeping. Runtime-only: it is never persisted and a
/// resumed session starts with none (the role map is read from the
/// configuration in force each time a phase is entered).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PhaseState {
    /// The phase the state's provider/model are in.
    pub(crate) active: Phase,
    /// What the user chose over each phase's configured role, per chat.
    pub(crate) plan: Option<Slot>,
    pub(crate) build: Option<Slot>,
    /// The side role's endpoint the user chose over the configured one.
    pub(crate) side: Option<String>,
    /// The endpoint the state's provider/model are the route of, when they
    /// are one: it carries the endpoint's own key reference into a request.
    pub(crate) live: Option<ResolvedEndpoint>,
    /// The phase was entered but its role endpoint could not serve, so the
    /// state still holds the previous model: leaving it records no choice.
    pub(crate) unserved: bool,
}

impl PhaseState {
    pub(crate) fn overridden(&self, phase: Phase) -> Option<&Slot> {
        match phase {
            Phase::Plan => self.plan.as_ref(),
            Phase::Build => self.build.as_ref(),
        }
    }

    pub(crate) fn set_override(&mut self, phase: Phase, slot: Option<Slot>) {
        match phase {
            Phase::Plan => self.plan = slot,
            Phase::Build => self.build = slot,
        }
    }
}

/// What a phase switch did, for the surfaces to say: the active phase, the
/// endpoint and model now in force, and why a role could not be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PhaseSwitch {
    pub(crate) phase: Phase,
    pub(crate) profile: Option<String>,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) problem: Option<String>,
}

impl PhaseSwitch {
    /// The one line a transcript shows for the switch.
    pub(crate) fn words(&self) -> String {
        let who = self
            .profile
            .as_deref()
            .map_or_else(String::new, |name| format!("{name}, "));
        match &self.problem {
            Some(problem) => format!(
                "{} phase: staying on {} ({who}{}) - {problem}",
                self.phase.as_str(),
                self.model,
                self.provider
            ),
            None => format!(
                "{} phase: {who}{} {}",
                self.phase.as_str(),
                self.provider,
                self.model
            ),
        }
    }
}

/// A permission-mode switch's effect on the phases: the switch it caused, when
/// `mode` moved the session between plan and build and a role is configured.
/// Every front calls this after it states the mode, so they cannot differ.
pub(crate) fn on_mode(
    state: &mut crate::interactive::session::state::SessionState,
    mode: saya_agent::PermissionMode,
    runtime: &crate::config::runtime::RuntimeConfig,
) -> Option<PhaseSwitch> {
    let phase = Phase::of(mode.decompose().1);
    enter(state, phase, &runtime.resolved, &runtime.secret_resolver())
}

/// [`on_mode`] for a front whose mode switch already moved the state's own
/// task posture (`agent_mode`): the phase follows it.
pub(crate) fn on_state(
    state: &mut crate::interactive::session::state::SessionState,
    runtime: &crate::config::runtime::RuntimeConfig,
) -> Option<PhaseSwitch> {
    let phase = Phase::of(state.agent_mode_parsed());
    enter(state, phase, &runtime.resolved, &runtime.secret_resolver())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
