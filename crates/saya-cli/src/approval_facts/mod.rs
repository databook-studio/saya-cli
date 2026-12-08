//! What a session's grant grammar may state about this surface's composition.
//!
//! Built once per session from the members the surface actually composed;
//! every member is `None` or empty where that capability does not exist here.
//! `/allow` reads it to refuse a token the composition cannot honour, so a
//! grant never claims a capability the code does not apply.

use std::path::PathBuf;

/// What the grant grammar may state about this surface's composition.
#[derive(Clone, Default)]
pub(crate) struct ApprovalFacts {
    /// The fetch member's presence.
    pub(crate) fetch: Option<FetchFacts>,
    /// The bound workspace root, where one binds.
    pub(crate) workspace_root: Option<PathBuf>,
    /// The host-command route's facts, when the route is composed: a
    /// workspace root bound plus a launch-or-user-layer statement. `None`
    /// parses no `command:` token.
    pub(crate) host: Option<HostFacts>,
    /// The session's deny list: bare program names every door refuses
    /// before grant, prompt, and bypass — session-wide, route-blind. Empty
    /// refuses nothing. Present even when the host route is off: deny gates
    /// the doors every session already has.
    pub(crate) denied_programs: Vec<String>,
}

/// The fetch member's presence in a composition.
#[derive(Clone)]
pub(crate) struct FetchFacts;

/// The host route's composition fact: present when a workspace root bound
/// and (where the platform needs one) a PATH is set. `/allow command:<x>`
/// and the shell's `command:` grant mapping consult its presence; it carries
/// no per-call fields.
#[derive(Clone)]
pub(crate) struct HostFacts;

impl HostFacts {
    /// The test seam: a composed route.
    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        Self
    }
}
