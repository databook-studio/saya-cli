//! The `saya -p` adapter: open in place, stream the job, stop on Ctrl-C, and
//! print the one result object.
//!
//! The operation itself lives in [`super::oneshot`]; this file owns only the
//! process surface — the sink, the signal, and the terminal events.

use super::{
    CodingApplication, CodingError, Launch, LaunchPlan, OneShotRequest,
    cli::find_git,
    generate_job_id, oneshot_finish, oneshot_repair,
    oneshot_session::HeadlessSession,
    oneshot_start,
    oneshot_structured::{self, StructuredSchema},
    root_mode::session_inputs,
};
use crate::{
    cli::RootMode,
    commands::output,
    config::runtime::RuntimeConfig,
    render::{RenderFormat, TerminalEvent},
    stream_render::TerminalSink,
};
use saya_agent::{AgentEventSink, AgentOutput, CancellationToken, NoopEventSink};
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
    schema: Option<StructuredSchema>,
) -> Result<i32, Box<dyn std::error::Error>> {
    let (state_root, program_dir) = session_inputs(&runtime)?;
    let spending = runtime.spending.clone();
    let git = find_git();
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
    application.set_paid_by(crate::spending::PaidBy::Chat(session.id().to_owned()));
    spending.chat_opened(session.id(), None);
    let application = Launch::Detached(plan.policy).compose(application);

    let mode = request.mode;
    let task = request.task.clone();
    let repair_request = request.clone();
    // The skills a job's run offers, read once like a session's, before the
    // run opens: a `/name` task may name one, or an own command.
    let config_home = crate::config::sources::user_config_dir();
    let offered = super::job_skills::offered(&application, &config_home);
    let message = super::oneshot_invoke::turn_text(&task, &offered, &config_home)?;
    let skills = offered.skills;
    // Documents the task names are read before the job opens. The model reads
    // any other file the task names itself.
    let documents: Arc<crate::documents::shelf::Shelf> = Arc::default();
    let read_from = matches!(workspace, crate::chat::Workspace::Here).then(|| folder.clone());
    let named = super::oneshot_documents::attach(&task, read_from, &documents).await?;
    let (message, task) = named.around(message, task);
    // The instruction rides on the turn's message only when the flag is
    // stated; the session still records the task as the user wrote it.
    let turn_task = match schema.as_ref() {
        Some(schema) => schema.task_with_instruction(&message),
        None => message,
    };
    let opened = session
        .open(&application, &state_root, async || {
            oneshot_start(&application, request, &plan, CancellationToken::new()).await
        })
        .await?;
    let job = opened.job;
    emit_started(&application, &job, mode, &plan, format);

    // A skipped skill file is said once on stderr, where `-p` keeps its notes,
    // and never on stdout.
    // Counted, never quoted: a skipped name comes from the repository, and
    // stderr is a terminal.
    let skipped = skills.notices().count();
    if skipped > 0 {
        eprintln!("skills: {skipped} skipped; `/skills` in a session says why");
    }
    let started = Instant::now();
    let seed = opened.seed.clone();
    // Ndjson streams every event; json and text keep stdout for the result
    // alone. Both read the same job.
    let result = drive(
        &job,
        sink_for(format),
        opened.seed,
        turn_task.clone(),
        skills,
        documents,
    )
    .await;

    let mut output = result.as_ref().ok().cloned();
    let result = oneshot_finish(&application, &job, result, started.elapsed()).await;
    let mut value = result.value;
    let mut exit_code = result.exit_code;
    let mut settled_job = job.clone();
    let mut structured = None;
    if let (Some(schema), Some(first)) = (schema.as_ref(), output.clone()) {
        let settled = oneshot_repair::settle(
            schema,
            &application,
            job.clone(),
            &plan,
            repair_request,
            oneshot_repair::FirstTurn {
                seed,
                task: turn_task,
                output: first,
            },
            || sink_for(format),
        )
        .await;
        if let Some(repair) = settled.repair.as_ref() {
            let wall = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            oneshot_repair::fold_totals(&mut value, repair, wall);
        }
        output = Some(settled.output);
        settled_job = settled.job;
        structured = Some(settled.checked);
    }
    let session_id = session.id().to_owned();
    // The session's record is written before the result: a surface that reads
    // the result may resume the session at once.
    if let Err(error) = session.settle(&settled_job, &task, output.as_ref()).await {
        eprintln!("the session record could not be saved: {error}");
    }
    if let Some(checked) = structured.as_ref() {
        let code =
            oneshot_structured::settle(&mut value, checked, matches!(format, RenderFormat::Text));
        if code != 0 {
            exit_code = code;
        }
    }
    if let Some(object) = value.as_object_mut() {
        object.insert("session_id".into(), serde_json::Value::String(session_id));
    }
    emit_result(value, format);
    let _ = std::io::stdout().flush();
    Ok(exit_code)
}

fn sink_for(format: RenderFormat) -> Arc<dyn AgentEventSink> {
    match format {
        RenderFormat::Ndjson => Arc::new(TerminalSink::new(RenderFormat::Ndjson)),
        RenderFormat::Text | RenderFormat::Json => Arc::new(NoopEventSink),
    }
}

/// Drives one job's run; Ctrl-C cancels it first, then awaits the run so
/// finalization records the Cancelled state the result and exit code read.
pub(super) async fn drive(
    job: &Arc<super::NativeCodingJob>,
    sink: Arc<dyn AgentEventSink>,
    seed: Vec<crate::chat::SettledTurn>,
    task: String,
    skills: Arc<crate::plugins::skills::Skills>,
    documents: Arc<crate::documents::shelf::Shelf>,
) -> Result<AgentOutput, CodingError> {
    let work = job.run_as_session_seeded(sink, seed, task, skills, documents);
    tokio::pin!(work);
    tokio::select! {
        result = &mut work => result,
        _ = tokio::signal::ctrl_c() => {
            job.cancel();
            work.await
        }
    }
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
