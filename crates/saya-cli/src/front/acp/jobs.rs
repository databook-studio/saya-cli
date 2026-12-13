//! `_saya/jobs/list`, `_saya/jobs/output` and `_saya/jobs/stop`: the commands a
//! session's model started in the background (`shell` with
//! `run_in_background`), for a host's jobs pane.
//!
//! A job is one of the root shell's background runs, read through the same
//! registry the model's `shell_output` and `shell_kill` use, so listing and
//! reading take nothing from the model, and stopping is the kill the model
//! itself could issue. The registry holds at most four running commands and
//! remembers the eight that ended last; the output of each is kept to 256 KiB
//! and passes the redaction every captured byte passes. A job is named
//! `<sessionId>:<n>`, so a request needs no session beside it.

use std::rc::Rc;
use std::sync::Arc;

use saya_harness::runner::{
    BackgroundRuns, MAX_BACKGROUND_RUNS, MAX_COMMAND_CHARS, MAX_RECENT_RUNS,
};
use saya_harness::runner::{RunStatus, RunView};
use serde_json::{Value, json};

use super::server::Server;
use super::session::Session;
use super::wire::{self, INVALID_PARAMS, RESOURCE_NOT_FOUND};

/// The most bytes of output one answer carries.
pub(super) const MAX_OUTPUT_BYTES: usize = 64 * 1024;
/// The most jobs one listing holds: the running ones and the recent ones.
pub(super) const MAX_JOBS: usize = MAX_BACKGROUND_RUNS + MAX_RECENT_RUNS;
/// The longest command summary, in characters.
pub(super) const MAX_COMMAND: usize = MAX_COMMAND_CHARS;

impl Session {
    /// The registry of the run's background commands, once the run's shell is
    /// composed (a shell composes with the run's first turn).
    fn job_runs(&self) -> Option<Arc<BackgroundRuns>> {
        let job = self.line.borrow().run_job();
        job.and_then(|job| job.handles().runs())
    }
}

fn started_at(row: &RunView) -> Option<String> {
    let millis = i64::try_from(row.started_unix_ms).ok()?;
    let moment = chrono::DateTime::from_timestamp_millis(millis)?;
    Some(moment.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

fn job_id(session: &str, run: u64) -> String {
    format!("{session}:{run}")
}

fn with_exit(mut row: Value, status: RunStatus) -> Value {
    if let Some(code) = status.exit_code() {
        row["exitCode"] = json!(code);
    }
    row
}

impl Server {
    pub(super) fn list_jobs(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let rows: Vec<RunView> = session
            .job_runs()
            .map(|runs| runs.view())
            .unwrap_or_default();
        let jobs: Vec<Value> = rows
            .iter()
            .take(MAX_JOBS)
            .map(|row| {
                let mut job = json!({
                    "id": job_id(&session.id, row.id),
                    "command": row.command,
                    "status": row.status.as_str(),
                });
                if let Some(at) = started_at(row) {
                    job["startedAt"] = json!(at);
                }
                with_exit(job, row.status)
            })
            .collect();
        Some(wire::response(id, json!({ "jobs": jobs })))
    }

    /// The registry and run a job id names: an open session's own, or the
    /// frame that refuses the request.
    fn job_of(&self, id: &Value, params: &Value) -> Result<(Arc<BackgroundRuns>, u64), String> {
        let invalid = |message: &str| wire::error(id, INVALID_PARAMS, message);
        let Some(named) = params.get("jobId").and_then(Value::as_str) else {
            return Err(invalid("jobId is required"));
        };
        let Some((session, run)) = named.rsplit_once(':') else {
            return Err(invalid(
                "jobId is not a job id: use an id from _saya/jobs/list",
            ));
        };
        let Ok(run) = run.parse::<u64>() else {
            return Err(invalid(
                "jobId is not a job id: use an id from _saya/jobs/list",
            ));
        };
        let found = self.sessions.borrow().get(session).cloned();
        let Some(session) = found else {
            return Err(wire::error(id, RESOURCE_NOT_FOUND, "session not found"));
        };
        match session.job_runs() {
            Some(runs) => Ok((runs, run)),
            None => Err(invalid("no such job")),
        }
    }

    pub(super) fn job_output(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let invalid = |message: &str| Some(wire::error(id, INVALID_PARAMS, message));
        let (runs, run) = match self.job_of(id, params) {
            Ok(found) => found,
            Err(frame) => return Some(frame),
        };
        let offset = match params.get("offset") {
            None | Some(Value::Null) => 0,
            Some(value) => match value.as_u64() {
                Some(offset) => offset,
                None => return invalid("offset must be a non-negative integer"),
            },
        };
        let limit = match params.get("limit") {
            None | Some(Value::Null) => MAX_OUTPUT_BYTES,
            Some(value) => match value.as_u64().and_then(|n| usize::try_from(n).ok()) {
                Some(limit) if (1..=MAX_OUTPUT_BYTES).contains(&limit) => limit,
                _ => return invalid("limit must be between 1 and 65536"),
            },
        };
        let Some(out) = runs.output(run, offset, limit) else {
            return invalid("no such job");
        };
        let answer = json!({
            "text": out.text,
            "offset": out.offset,
            "nextOffset": out.next,
            "totalBytes": out.end,
            "droppedBytes": out.dropped,
            "status": out.status.as_str(),
        });
        Some(wire::response(id, with_exit(answer, out.status)))
    }

    pub(super) fn stop_job(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let (runs, run) = match self.job_of(id, params) {
            Ok(found) => found,
            Err(frame) => return Some(frame),
        };
        let Some(status) = runs.stop(run) else {
            return Some(wire::error(id, INVALID_PARAMS, "no such job"));
        };
        Some(wire::response(
            id,
            with_exit(json!({"status": status.as_str()}), status),
        ))
    }
}
