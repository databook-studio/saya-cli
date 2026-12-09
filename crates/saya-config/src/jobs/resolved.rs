use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedFetchJobs {
    /// Per-file download ceiling, in bytes.
    pub max_file_bytes: u64,
    /// Ceiling on total download bytes across the whole run.
    pub max_run_bytes: u64,
    /// Wall-clock budget for one download request, in seconds.
    pub timeout_seconds: u64,
}

impl Default for ResolvedFetchJobs {
    /// The conservative defaults — the same numbers an absent
    /// `[jobs.fetch]` resolves to.
    fn default() -> Self {
        Self {
            max_file_bytes: FETCH_MAX_FILE_BYTES,
            max_run_bytes: FETCH_MAX_RUN_BYTES,
            timeout_seconds: FETCH_TIMEOUT_SECONDS,
        }
    }
}

/// The `[jobs]` section resolved. The run ceilings live in `[limits.run]`
/// (`ResolvedRunLimits`); what is left is the download budget, which is a
/// budget with concrete defaults rather than a ceiling a run declares.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResolvedJobs {
    /// Download budget defaults for `http_download`. Always
    /// concrete: a run with nothing declared is bounded by the conservative
    /// defaults.
    pub fetch: ResolvedFetchJobs,
    /// Whether a layer stated `[jobs.fetch]`. Nothing reads the table since
    /// `saya run` became a job; this only lets `config doctor` say so.
    pub fetch_stated: bool,
}

impl ResolvedJobs {
    /// The one-line notice a stated `[jobs.fetch]` earns, or `None`. The table
    /// still parses so no config breaks; a job's fetch scope is `saya start
    /// --fetch`.
    pub fn fetch_ignored_note(&self) -> Option<&'static str> {
        self.fetch_stated.then_some(FETCH_IGNORED_NOTE)
    }
}

const FETCH_IGNORED_NOTE: &str = "[jobs.fetch] is ignored since 0.5.6: `saya run` became a job \
    and nothing reads this table. A job's web fetch is limited with `saya start --fetch \
    <scheme>+<host>`; remove the section to silence this note.";

/// The resolved session deny list, from user-layer `[session_commands]
/// deny`. Refusal-only: bare program names, sorted and deduped, that every
/// session door refuses before grant, prompt, and bypass. Empty when nothing
/// is denied.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResolvedSessionDeny {
    /// The denied programs, sorted, deduped.
    pub programs: Vec<String>,
}

/// Resolves `[session_commands] deny`: every entry is a bare name — never a
/// path, traversal, prefix, or glob — refused at resolve time with a typed
/// error. Sorted and deduped, so the journal's start event and the status
/// line carry one canonical order.
pub(crate) fn resolve_session_deny(
    file: crate::model::SessionCommandsFile,
) -> Result<ResolvedSessionDeny, ConfigError> {
    let mut programs: Vec<String> = file.deny;
    for program in &programs {
        if !is_bare_name(program) {
            return Err(ConfigError::InvalidSessionDeny {
                program: program.clone(),
                reason: "a deny entry is a bare program name, never a path, traversal, \
                     prefix, or glob",
            });
        }
    }
    programs.sort();
    programs.dedup();
    Ok(ResolvedSessionDeny { programs })
}

const RETIRED_NOTE: &str = "[host_commands] is retired and has no effect: commands run through \
    the `shell` tool. Narrow them with `--deny` or `[session_commands] deny`, and allow a program \
    with `--allow command:<program>` or `/allow`; remove the section to silence this note.";

/// Effective host-command defaults, resolved from `[host_commands]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedHostCommands {
    /// Parent variables the built child environment carries, by name.
    pub pass_env: Vec<String>,
    /// Per-call ceiling in seconds; a call may narrow it, never widen it.
    pub timeout_seconds: u64,
    /// Whether the user layer stated a key under `[host_commands]`.
    pub stated: bool,
}

impl Default for ResolvedHostCommands {
    fn default() -> Self {
        Self {
            pass_env: Vec::new(),
            timeout_seconds: HOST_COMMANDS_TIMEOUT_SECONDS,
            stated: false,
        }
    }
}

impl ResolvedHostCommands {
    /// The one-line notice a stated `[host_commands]` earns, or `None`. The
    /// section shaped the withdrawn `run_command` lane; it still parses so no
    /// config breaks, and nothing reads it.
    pub fn retired_note(&self) -> Option<&'static str> {
        self.stated.then_some(RETIRED_NOTE)
    }
}
