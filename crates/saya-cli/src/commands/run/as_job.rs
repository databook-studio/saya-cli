//! `saya run "<goal>" --allow <scopes>`, lowered onto a job.
//!
//! The goal is the job's task; the `--allow` scopes are its approval, so the
//! job starts approved with exactly the scope they state — in a terminal and
//! headless alike, because a command-line job has no operator to answer a
//! submitted plan. The scopes map onto what a job already has:
//!
//! - `none` states a read-only job: no `--write` path.
//! - `workspace-write` is `--write .`.
//! - `fetch:<scheme>+<host>` is `--fetch <scheme>+<host>`: the job's
//!   `web_fetch` reaches those hosts without a prompt and no others.
//! - `sql:<connection>` is `--database-profile <connection>`.
//!
//! `--budget` keys map onto the job's own limits, which the `--coding-max-*`
//! flags state; a key with no job flag is refused with the key to set.

use crate::cli::{Command, GlobalOptions, StartCommand};

/// The one line `saya run` prints on stderr when it starts a job.
pub(crate) const NOTE: &str = "saya run now starts a job; see saya job list";

/// What bypass is refused with: a run's approval is its scopes.
pub(crate) const BYPASS_REFUSAL: &str =
    "a run's approval is its `--allow` scopes; bypass is a session mode";

/// Lowers a fresh `saya run` onto the `saya start` it stands for, and states
/// whether it did. Any other command comes back unchanged.
pub(crate) fn lower(
    command: Command,
    options: &GlobalOptions,
) -> Result<(Command, GlobalOptions, bool), String> {
    let Command::Run {
        prompt,
        allow,
        budget,
        command: None,
    } = command
    else {
        return Ok((command, options.clone(), false));
    };
    let task = prompt
        .map(|text| text.trim().to_owned())
        .unwrap_or_default();
    if task.is_empty() {
        return Err("run requires a goal: `saya run \"<goal>\" --allow <scopes>`".to_owned());
    }
    if allow.is_empty() {
        return Err(
            "saya run refuses to start without --allow <scopes>: the scopes are the \
                    job's approval, so state them up front (`--allow none` for a read-only job)"
                .to_owned(),
        );
    }
    let approved = super::scopes::parse(&allow, super::scopes::Surface::Run)?;
    let mut options = options.clone();
    apply_budgets(&budget, &mut options)?;
    let fetch = approved
        .capabilities
        .fetch
        .iter()
        .flat_map(|scope| &scope.destinations)
        .map(|destination| format!("{}+{}", destination.scheme, destination.host))
        .collect();
    let database_profiles = approved
        .tokens
        .iter()
        .filter_map(|token| token.strip_prefix("sql:"))
        .map(str::to_owned)
        .collect();
    let start = StartCommand {
        repository: ".".into(),
        program_dir: crate::cli::default_program_dir(),
        words: vec![task],
        write_paths: if approved.capabilities.workspace_write {
            vec![".".to_owned()]
        } else {
            Vec::new()
        },
        database_profiles,
        fetch,
        plan: false,
        approve: true,
        in_place: false,
        managed: false,
        theme: None,
        show_thinking: false,
    };
    Ok((Command::Start(start), options, true))
}

/// Folds `--budget KEY=VALUE` onto the job limits its `--coding-max-*` flags
/// state. Every key is typed; a zero is a typo, never clamped.
fn apply_budgets(tokens: &[String], options: &mut GlobalOptions) -> Result<(), String> {
    for token in tokens {
        let Some((key, value)) = token.split_once('=') else {
            return Err(format!("budget `{token}` must be KEY=VALUE; {KNOWN}"));
        };
        let number: u64 = value
            .parse()
            .map_err(|_| format!("budget `{key}` needs a whole number, got `{value}`"))?;
        if number == 0 {
            return Err(format!(
                "budget `{key}=0` is a typo, not an intent; use 1 or more"
            ));
        }
        match key {
            "wall-clock" => options.coding_max_elapsed_seconds = Some(number),
            "tokens.orchestrator" => options.coding_max_job_tokens = Some(number),
            "turns" => {
                options.coding_max_logical_model_requests =
                    Some(usize::try_from(number).map_err(|_| {
                        format!("budget `{key}={value}` is larger than a job accepts")
                    })?);
            }
            "tool-calls" => {
                return Err(
                    "budget `tool-calls` has no job flag: set `tool_calls` under \
                            `[limits.job]` in config"
                        .to_owned(),
                );
            }
            other => return Err(format!("unknown budget key `{other}`; {KNOWN}")),
        }
    }
    Ok(())
}

const KNOWN: &str = "known budgets: wall-clock=<seconds>, turns=<n>, tokens.orchestrator=<n>";
