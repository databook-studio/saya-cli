//! `[ai.roles]` — which declared endpoint serves each phase of a session —
//! with `[ai.review]` and `[ai.escalation]`, the two settings that say WHEN
//! the review and escalate roles run (never where traffic goes).

use std::collections::BTreeMap;

use saya_types::is_name_shaped;
use serde::Deserialize;

use crate::{ConfigError, ORCHESTRATOR_ROLE, ResolvedEndpoint};

/// The roles that name exactly one endpoint, in the order they are reported.
/// `fallback` is a list and is read from [`ResolvedRoles::fallback`].
pub const ROLE_NAMES: [&str; 5] = ["plan", "build", "side", "review", "escalate"];

/// The longest `[ai.roles] fallback` chain: a reviewed bound.
pub const MAX_FALLBACK_CHAIN: usize = 4;

/// `[ai.roles]` as written: each value names a `[[ai.endpoints]]` entry or
/// `orchestrator`. An unknown key is a parse error naming it.
///
/// Trust: the project layer may set a role, but only to a name the trusted
/// layers declared — a project cannot add an endpoint (see
/// `layers/protected.rs`), so a repository can say "plan with `planner`" and
/// never add a destination or a key.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RolesFile {
    pub plan: Option<String>,
    pub build: Option<String>,
    pub side: Option<String>,
    /// Serves `/review`; absent reviews on the build model.
    pub review: Option<String>,
    /// Takes over when a turn is stuck (`[ai.escalation]` says when).
    pub escalate: Option<String>,
    /// Ordered endpoints tried when the serving one stays unavailable.
    pub fallback: Option<Vec<String>>,
}

/// `[ai.review]`: whether a review follows a build turn on its own.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewFile {
    pub auto: Option<ReviewAuto>,
}

/// `[ai.escalation]`: how a stuck turn reaches the escalate role.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EscalationFile {
    pub when: Option<EscalationWhen>,
}

/// When a review runs without being asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewAuto {
    #[default]
    Off,
    AfterChanges,
}

/// How escalation is triggered: never, after the user agrees, or at once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EscalationWhen {
    #[default]
    Off,
    Ask,
    Auto,
}

/// The roles after validation: every name is a declared endpoint.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResolvedRoles {
    pub plan: Option<String>,
    pub build: Option<String>,
    pub side: Option<String>,
    pub review: Option<String>,
    pub escalate: Option<String>,
    /// At most [`MAX_FALLBACK_CHAIN`] distinct names, in order.
    pub fallback: Vec<String>,
    pub review_auto: ReviewAuto,
    /// `ask` by default when `escalate` is set, else `off`.
    pub escalation_when: EscalationWhen,
}

impl ResolvedRoles {
    /// The endpoint a role names, by role name (see [`ROLE_NAMES`]).
    pub fn get(&self, role: &str) -> Option<&str> {
        match role {
            "plan" => self.plan.as_deref(),
            "build" => self.build.as_deref(),
            "side" => self.side.as_deref(),
            "review" => self.review.as_deref(),
            "escalate" => self.escalate.as_deref(),
            _ => None,
        }
    }
}

pub(crate) fn resolve_roles(
    file: &RolesFile,
    review: &ReviewFile,
    escalation: &EscalationFile,
    endpoints: &BTreeMap<String, ResolvedEndpoint>,
) -> Result<ResolvedRoles, ConfigError> {
    let name_of = |role: &'static str, name: &String| {
        if is_name_shaped(name) && endpoints.contains_key(name) {
            Ok(name.clone())
        } else {
            Err(ConfigError::UnknownRoleEndpoint {
                role,
                name: name.chars().take(64).collect(),
            })
        }
    };
    let check = |role: &'static str, value: &Option<String>| {
        value.as_ref().map(|name| name_of(role, name)).transpose()
    };
    debug_assert!(endpoints.contains_key(ORCHESTRATOR_ROLE));
    let mut fallback: Vec<String> = Vec::new();
    let listed = file.fallback.as_deref().unwrap_or_default();
    for name in listed {
        let name = name_of("fallback", name)?;
        if !fallback.contains(&name) {
            fallback.push(name);
        }
    }
    if fallback.len() > MAX_FALLBACK_CHAIN {
        return Err(ConfigError::FallbackChainTooLong {
            max: MAX_FALLBACK_CHAIN,
            len: fallback.len(),
        });
    }
    let escalate = check("escalate", &file.escalate)?;
    let escalation_when = escalation.when.unwrap_or(if escalate.is_some() {
        EscalationWhen::Ask
    } else {
        EscalationWhen::Off
    });
    Ok(ResolvedRoles {
        plan: check("plan", &file.plan)?,
        build: check("build", &file.build)?,
        side: check("side", &file.side)?,
        review: check("review", &file.review)?,
        escalate,
        fallback,
        review_auto: review.auto.unwrap_or_default(),
        escalation_when,
    })
}
