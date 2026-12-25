//! What a session's run is asked for: its job request, the id it takes and the
//! paths it may write.

use saya_types::JobId;

use super::workspace_shape::WorkspaceShape;
use crate::commands::coding::{CodingError, CodingJobRequest, JobOrigin};

/// The job request a session's run is created with: the session's name as the
/// job's label and — unless that name is already a run's — its id, and the
/// write scope its folder's shape allows.
///
/// `request.task` is a real, stable label — every helper brief reads it — and
/// never the first message: a prepared run's first message is `run_next_turn`,
/// and that message, not this label, is what the optional tools are advertised
/// from (the root states it as the run's own request on the first turn).
///
/// The request states the origin `session`: a chat session and every `saya ask`
/// open a job, and this is the one place either builds its request, so a
/// `saya job list` can tell them from the CLI's own without asking anybody.
///
/// `taken` is the artifacts root's answer about the session's own name: a
/// session opens a run more than once — a resumed session's next process says
/// the same name the process before it did — and a run's private artifacts are
/// keyed by its job id, so an id already used meets its own snapshot and the
/// run is refused. Such a run states the session's name plus the instant and
/// process that opened it; every other run keeps the plain name, so nothing
/// else about a run's identity moves.
pub(super) fn request(
    session: &str,
    shape: &WorkspaceShape,
    taken: bool,
) -> Result<CodingJobRequest, CodingError> {
    let id = if taken {
        run_name(session)
    } else {
        session.to_owned()
    };
    let job = JobId::parse(&id).map_err(CodingError::owner)?;
    let task = format!("session {session}");
    CodingJobRequest::new(job, task, write_scope(shape))?.with_origin(JobOrigin::Session)
}

/// The job id a run takes when the session's own name is already a run's: the
/// name, cut to fit, plus the instant and process that opened this run.
fn run_name(session: &str) -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    let suffix = format!("-p{millis}-{}", std::process::id());
    let keep = session.len().min(128 - suffix.len());
    format!("{}{suffix}", &session[..keep])
}

/// The paths a run of this shape may write: the folder itself when nothing holds
/// its lease, and nothing when another owner does or the folder cannot be a
/// root at all — a run that writes nothing is the read-only root the core
/// already knows.
fn write_scope(shape: &WorkspaceShape) -> Vec<String> {
    match shape {
        WorkspaceShape::Writable => vec![".".to_owned()],
        WorkspaceShape::ReadOnlyFiles { .. } | WorkspaceShape::NoWorkspace { .. } => Vec::new(),
    }
}
