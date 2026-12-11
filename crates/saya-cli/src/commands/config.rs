use crate::cli::{ConfigCommand, DoctorTaskArg, KeyCommand};
use crate::config;
use crate::config::doctor_task::{DoctorTask, TaskReadiness, add_local_checks, readiness};
use crate::config::runtime::RuntimeConfig;
use crate::render::{RenderFormat, TerminalEvent};

use super::output::{emit, failure_message, result};

pub(super) fn run(
    command: ConfigCommand,
    runtime: &RuntimeConfig,
    format: RenderFormat,
) -> Result<i32, Box<dyn std::error::Error>> {
    match command {
        ConfigCommand::Init { project } => run_init(format, project),
        // Dispatched before any configuration is loaded: a key command needs
        // no runtime, and must work before a config exists.
        ConfigCommand::Key { .. } => unreachable!("handled in dispatch"),
        ConfigCommand::Doctor {
            task,
            discover_local,
        } => run_doctor(runtime, format, task, discover_local),
        ConfigCommand::Show { explain } => {
            let output = if explain {
                let explanation = config::explain::explain(runtime);
                match format {
                    RenderFormat::Text => config::explain::text(&explanation),
                    _ => serde_json::to_string(&explanation)?,
                }
            } else {
                let value = runtime.resolved.redacted_diagnostics();
                match format {
                    RenderFormat::Text => serde_json::to_string_pretty(&value)?,
                    _ => serde_json::to_string(&value)?,
                }
            };
            println!("{output}");
            Ok(0)
        }
    }
}

impl From<DoctorTaskArg> for DoctorTask {
    fn from(arg: DoctorTaskArg) -> Self {
        match arg {
            #[cfg(feature = "databases")]
            DoctorTaskArg::Query => Self::Query,
            DoctorTaskArg::Ai => Self::Ai,
            DoctorTaskArg::Coding => Self::Coding,
        }
    }
}

/// Without `--task` the flat report keeps its bytes and exit code; with one,
/// readiness is one structured `doctor_task` event and exit 0 (ready) / 3
/// (not ready). `cwd` comes from the process, never `--workspace`, which
/// subcommands refuse.
fn run_doctor(
    runtime: &RuntimeConfig,
    format: RenderFormat,
    task: Option<DoctorTaskArg>,
    discover_local: bool,
) -> Result<i32, Box<dyn std::error::Error>> {
    let Some(arg) = task else {
        let diagnosis = crate::config::doctor::report(runtime);
        result(diagnosis.lines.join("\n"), format)?;
        return Ok(diagnosis.exit_code());
    };
    let task = DoctorTask::from(arg);
    let cwd = std::env::current_dir()?;
    let mut readiness: TaskReadiness = readiness(runtime, task, &cwd);
    add_local_checks(
        &mut readiness,
        task,
        discover_local,
        crate::local_models::discover_blocking,
    );
    emit(
        TerminalEvent::DoctorTask {
            task: task.name().to_string(),
            ready: readiness.ready,
            checks: readiness.checks,
        },
        format,
    );
    Ok(if readiness.ready { 0 } else { 3 })
}

pub(super) fn run_init(
    format: RenderFormat,
    project: bool,
) -> Result<i32, Box<dyn std::error::Error>> {
    let cwd = std::env::current_dir();
    let message = match cwd {
        Ok(cwd) if project => config::init::create_project_files(&cwd),
        Ok(cwd) => {
            // Default: the trusted user layer, so a following command does not
            // warn. If a project config already exists,
            // append a one-line hint (not a migration) — folded into the result
            // message so the structured --format envelopes stay on stdout and
            // stderr stays empty.
            let user_dir = config::sources::user_config_dir();
            match config::init::create_user_files(&user_dir) {
                Ok(message) => Ok(notice_existing_project_config(message, &cwd)),
                Err(error) => Err(error),
            }
        }
        Err(error) => Err(error),
    };
    match message {
        Ok(message) => result(message, format),
        Err(error) => failure_message(2, config::init::error_message(&error), format),
    }
}

/// If the cwd already has a `.saya/config.toml`, say so once. The default
/// `config init` writes the trusted user layer; the existing project config
/// stays untrusted, and a user who meant to refresh it has `--project` and
/// `saya config doctor` to reach for.
fn notice_existing_project_config(mut message: String, cwd: &std::path::Path) -> String {
    if cwd.join(".saya/config.toml").exists() {
        message.push_str(
            "\nNote: this project already has a .saya/config.toml. It stays \
             untrusted; run `saya config doctor` to see how to apply it, or \
             `saya config init --project` to refresh the project templates.",
        );
    }
    message
}

/// `saya config key set|delete`: the OS key store and (for `set`) stdin, with
/// echo off when stdin is a terminal.
pub(super) fn run_key(
    command: KeyCommand,
    format: RenderFormat,
) -> Result<i32, Box<dyn std::error::Error>> {
    let keys = saya_config::os_key_store();
    let outcome = match command {
        KeyCommand::Set { name } => {
            let hidden = crate::secret_input::stdin_is_terminal();
            config::key::set(
                &*keys,
                &name,
                &mut std::io::stdin().lock(),
                hidden,
                &mut std::io::stderr(),
            )
        }
        KeyCommand::Delete { name } => config::key::delete(&*keys, &name),
    };
    match outcome {
        Ok(message) => result(message, format),
        Err(message) => failure_message(2, message, format),
    }
}
