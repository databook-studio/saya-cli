//! The `saya -p` adapter: open in place, stream the job, stop on Ctrl-C, and
//! print the one result object.
//!
//! The operation itself lives in [`super::oneshot`]; this file owns only the
//! process surface — the sink, the signal, and the terminal events.

use super::{
    CodingApplication, Launch, LaunchPlan, OneShotRequest, cli::find_git, generate_job_id,
    oneshot_finish, oneshot_session::HeadlessSession, oneshot_start, root_mode::session_inputs,
};
use crate::{
    cli::RootMode,
    commands::output,
    config::runtime::RuntimeConfig,
    render::{RenderFormat, TerminalEvent},
    stream_render::TerminalSink,
};
use saya_agent::{AgentEventSink, CancellationToken, NoopEventSink};
use saya_store::SqliteStateStore;
use std::{io::Write as _, path::Path, sync::Arc, time::Instant};

/// Runs one `-p` task to completion and returns the process exit code. A
/// refusal before the run starts — a session that cannot be claimed or resumed
/// — is an error the caller states as a usage answer.
///
/// `resume` names a saved session the task continues; without it the run is a
/// fresh session named by the request's id.
pub(crate) async fn run(
    mut request: OneShotRequest,
    plan: LaunchPlan,
    format: RenderFormat,
    runtime: RuntimeConfig,
    resume: Option<String>,
) -> Result<i32, Box<dyn std::error::Error>> {
    let (state_root, program_dir) = session_inputs(&runtime)?;
    let git = find_git()?;
    let session = match resume.as_deref() {
        Some(id) => HeadlessSession::resume(id, &runtime).await?,
        None => {
            let id = request
                .job_id
                .clone()
                .unwrap_or_else(|| generate_job_id().to_string());
            request.job_id = Some(id.clone());
            let folder = std::fs::canonicalize(".").map_err(|error| error.to_string())?;
            HeadlessSession::fresh(&id, &runtime, request.mode, &folder).await?
        }
    };
    let store = SqliteStateStore::new(crate::state_path::state_db_path());
    // The folder's shape decides the root, as it does for a session: a folder
    // that cannot root an in-place job (the home directory, a filesystem root)
    // is a folder the run has no workspace in, not a reason to refuse the task.
    let folder = std::fs::canonicalize(".").map_err(|error| error.to_string())?;
    let workspace = crate::chat::workspace_shape(&folder, &state_root, session.id()).workspace();
    let token = CancellationToken::new();
    let (application, plan) = match workspace {
        crate::chat::Workspace::None => {
            let application = CodingApplication::session_without_workspace(
                runtime,
                store,
                &folder,
                RootMode::NoWorkspace,
                &state_root,
                &token,
            )
            .await?;
            // Nothing here can be written: the plan states no scope.
            request.write_paths.clear();
            let plan = LaunchPlan {
                write_paths: Vec::new(),
                ..plan
            };
            (application, plan)
        }
        crate::chat::Workspace::Here => {
            let application = CodingApplication::open_default_with_mode(
                runtime,
                store,
                Path::new("."),
                &state_root,
                &git,
                &program_dir,
                RootMode::InPlace,
                &token,
            )
            .await?;
            (application, plan)
        }
    };
    let application = Launch::Detached(plan.policy).compose(application);

    let mode = request.mode;
    let task = request.task.clone();
    let opened = session
        .open(&application, &state_root, async || {
            oneshot_start(&application, request, &plan, CancellationToken::new()).await
        })
        .await?;
    let job = opened.job;
    emit_started(&application, &job, mode, &plan, format);

    // The skills a job's run offers, read once like a session's: a skipped file
    // is said once on stderr, where `-p` keeps its notes, and never on stdout.
    let skills = job.load_skills();
    // Counted, never quoted: a skipped name comes from the repository, and
    // stderr is a terminal.
    let skipped = skills.notices().count();
    if skipped > 0 {
        eprintln!("skills: {skipped} skipped; `/skills` in a session says why");
    }
    let started = Instant::now();
    // Ndjson streams every event; json and text keep stdout for the result
    // alone. Both read the same job.
    let sink: Arc<dyn AgentEventSink> = match format {
        RenderFormat::Ndjson => Arc::new(TerminalSink::new(RenderFormat::Ndjson)),
        RenderFormat::Text | RenderFormat::Json => Arc::new(NoopEventSink),
    };
    let work = job.run_as_session_seeded(sink, opened.seed, task.clone(), skills);
    tokio::pin!(work);
    let result = tokio::select! {
        result = &mut work => result,
        _ = tokio::signal::ctrl_c() => {
            // Cancel first, then await the run so finalization records the
            // Cancelled state the result and exit code read.
            job.cancel();
            work.await
        }
    };

    let output = result.as_ref().ok().cloned();
    let result = oneshot_finish(&application, &job, result, started.elapsed()).await;
    let session_id = session.id().to_owned();
    // The session's record is written before the result: a surface that reads
    // the result may resume the session at once.
    if let Err(error) = session.settle(&job, &task, output.as_ref()).await {
        eprintln!("the session record could not be saved: {error}");
    }
    let mut value = result.value;
    if let Some(object) = value.as_object_mut() {
        object.insert("session_id".into(), serde_json::Value::String(session_id));
    }
    emit_result(value, format);
    let _ = std::io::stdout().flush();
    Ok(result.exit_code)
}

/// The stream's first line. Json keeps its one-object stdout contract, so it
/// states nothing here; text says `job <id>` on stderr.
fn emit_started(
    application: &CodingApplication,
    job: &super::NativeCodingJob,
    mode: super::OneShotMode,
    plan: &LaunchPlan,
    format: RenderFormat,
) {
    if matches!(format, RenderFormat::Json) {
        return;
    }
    output::emit(
        TerminalEvent::JobStarted {
            job_id: job.job_id().to_string(),
            cwd: application.root_path().display().to_string(),
            permission_mode: mode.as_str().to_owned(),
            write_paths: plan.write_paths.clone(),
        },
        format,
    );
}

/// The stream's last line: the result document. The library value carries its
/// own `event` key for `saya start`; the terminal event supplies the tag, so
/// it is removed here rather than serialized twice.
fn emit_result(mut value: serde_json::Value, format: RenderFormat) {
    if let Some(object) = value.as_object_mut() {
        object.remove("event");
    }
    output::emit(TerminalEvent::JobResult { value }, format);
}
