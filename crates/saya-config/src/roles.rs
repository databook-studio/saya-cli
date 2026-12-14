//! `[ai.roles]` — which declared endpoint serves each phase of a session.

use std::collections::BTreeMap;

use saya_types::is_name_shaped;
use serde::Deserialize;

use crate::{ConfigError, ORCHESTRATOR_ROLE, ResolvedEndpoint};

/// The phases a role can name, in the order they are reported.
pub const ROLE_NAMES: [&str; 3] = ["plan", "build", "side"];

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
}

/// The roles after validation: every name is a declared endpoint.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResolvedRoles {
    pub plan: Option<String>,
    pub build: Option<String>,
    pub side: Option<String>,
}

impl ResolvedRoles {
    /// The endpoint a role names, by role name (`plan`, `build`, `side`).
    pub fn get(&self, role: &str) -> Option<&str> {
        match role {
            "plan" => self.plan.as_deref(),
            "build" => self.build.as_deref(),
            "side" => self.side.as_deref(),
            _ => None,
        }
    }
}

pub(crate) fn resolve_roles(
    file: &RolesFile,
    endpoints: &BTreeMap<String, ResolvedEndpoint>,
) -> Result<ResolvedRoles, ConfigError> {
    let check = |role: &'static str, value: &Option<String>| match value {
        None => Ok(None),
        Some(name) if is_name_shaped(name) && endpoints.contains_key(name) => {
            Ok(Some(name.clone()))
        }
        Some(name) => Err(ConfigError::UnknownRoleEndpoint {
            role,
            name: name.chars().take(64).collect(),
        }),
    };
    debug_assert!(endpoints.contains_key(ORCHESTRATOR_ROLE));
    Ok(ResolvedRoles {
        plan: check("plan", &file.plan)?,
        build: check("build", &file.build)?,
        side: check("side", &file.side)?,
    })
}
