//! The session's host-lane composition, once per session process: whether a
//! workspace root bound (and a PATH is set where the platform needs one).
//! Commands run through the `shell` tool; the composition keeps only the fact
//! the `command:` grant mapping and the status header's `host:` segment read.
//! A project-layer `[host_commands]` is a typed resolve error before this
//! module ever runs (see `saya-config`); a user-layer one is retired and earns
//! a one-line startup notice.

/// What the launch stated about the lane: the `--deny` refusals and the
/// user-layer config — read together, once, at composition. Nothing here
/// decides whether the lane composes: a bound root does. Launch `--allow`
/// seeds are handled by the session grant flow after composition.
pub(crate) struct HostLaunch {
    deny: Vec<String>,
    config: saya_config::ResolvedHostCommands,
}

impl HostLaunch {
    /// Reads the launch statement: the session's `--deny` refusals and the
    /// resolved user-layer `[host_commands]`.
    pub(crate) fn from_options(
        options: &crate::cli::GlobalOptions,
        runtime: &RuntimeConfig,
    ) -> Self {
        Self {
            deny: options.deny.clone(),
            config: runtime.resolved.host_commands.clone(),
        }
    }

    /// A launch with no statement: no refusals, over the runtime's own
    /// resolved `[host_commands]` shaping. The lane still composes wherever
    /// a root binds — unstated is not off.
    pub(crate) fn unstated(runtime: &RuntimeConfig) -> Self {
        Self {
            deny: Vec::new(),
            config: runtime.resolved.host_commands.clone(),
        }
    }

    /// The test seam: a launch over the runtime's own resolved
    /// `[host_commands]`.
    #[cfg(test)]
    pub(crate) fn for_tests_stated(runtime: &RuntimeConfig) -> Self {
        Self::from_options(
            &crate::cli::GlobalOptions {
                deny: Vec::new(),
                ..Default::default()
            },
            runtime,
        )
    }

    /// The test seam: a launch carrying only `--deny` refusals —
    /// refusal-only, composes nothing on its own.
    #[cfg(test)]
    pub(crate) fn from_deny_for_tests(deny: Vec<String>) -> Self {
        Self {
            deny,
            config: saya_config::ResolvedHostCommands::default(),
        }
    }

    /// The test seam: a launch over an explicit `[host_commands]` resolution.
    #[cfg(test)]
    pub(crate) fn from_config_for_tests(config: saya_config::ResolvedHostCommands) -> Self {
        Self {
            deny: Vec::new(),
            config,
        }
    }

    /// The launch's `--deny` refusals, verbatim and in order.
    pub(crate) fn deny_list(&self) -> Vec<String> {
        self.deny.clone()
    }
}

use crate::config::runtime::RuntimeConfig;

/// The no-PATH fact, said on the composition notice seam at startup: the
/// lane needs the parent's PATH to resolve the child's programs, so without
/// one the lane composes nothing — and the session continues without it.
/// The register matches the unbound-workspace notice: the fact, why the
/// tool is absent, and the remedy.
pub(crate) const NO_PATH_NOTICE: &str = "No PATH is set, so the host-command lane is not composed: \
    host commands are unavailable; set PATH to reach host programs.";

/// Composes the lane from an explicit PATH value: `None` — no PATH in the
/// environment — composes the lane away with the no-PATH notice, never an
/// error. A missing PATH disables the lane, not the session: cron jobs,
/// systemd units, and minimal containers start fine, minus host commands.
/// Nothing here can refuse a session: the retired `[host_commands]` keys
/// shape nothing, so the only addition is their one-line notice.
pub(crate) fn compose_host_lane(
    launch: &HostLaunch,
    workspace_root: Option<&std::path::Path>,
    path: Option<String>,
) -> Result<(Option<SessionHost>, Option<String>), String> {
    let retired = launch.config.retired_note().map(str::to_owned);
    if workspace_root.is_none() {
        return Ok((None, retired));
    }
    if !path_present(&path) {
        let notice = [Some(NO_PATH_NOTICE.to_owned()), retired]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n");
        return Ok((None, Some(notice)));
    }
    let host = SessionHost {
        facts: crate::approval_facts::HostFacts,
    };
    Ok((Some(host), retired))
}

/// Whether a PATH is available to the lane. Unix needs the variable, and its
/// absence is the no-PATH notice. Windows always has a system-defined search
/// path — the process and system directories — even when the variable is
/// missing, so the lane composes over that rather than reporting a lane
/// Windows cannot actually be missing.
fn path_present(path: &Option<String>) -> bool {
    cfg!(windows) || path.is_some()
}

/// What composing the lane produced: the fact `/allow` consults — or
/// nothing, when no workspace root bound or no PATH is set (the no-PATH seam
/// above composes the lane away).
pub(crate) struct SessionHost {
    /// The fact `/allow command:<x>` consults.
    pub(crate) facts: crate::approval_facts::HostFacts,
}

#[cfg(test)]
#[path = "session_host_tests.rs"]
mod session_host_tests;
