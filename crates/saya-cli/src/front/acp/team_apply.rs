//! `_saya/team/review` and `_saya/team/apply`: a writing worker's changes, read
//! as a diff and brought into the folder only after the person says yes.
//!
//! Both answer through the operations the `/job review` and `/job apply` verbs
//! use. An apply puts one `session/request_permission` to the host, naming the
//! worker and what it would change, and only a clear yes goes on: the job's own
//! staleness check then refuses a folder that moved since the review.

use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};

use super::super::permission;
use super::super::server::Server;
use super::super::session::Session;
use super::super::updates::one_line;
use super::super::wire::{self, INVALID_PARAMS, RESOURCE_NOT_FOUND};
use super::Known;
use crate::agent::tools::consent::Answer;
use crate::commands::coding::NativeCodingJob;
use crate::commands::coding::team::WorkerReview;

/// The most diff bytes the permission request carries.
const ASK_DIFF_BYTES: usize = 8 * 1024;
/// The longest title, in characters.
const TITLE_CHARS: usize = 200;

/// The worker a request names, with its run: or the frame that refuses.
fn target(
    session: &Session,
    id: &Value,
    params: &Value,
) -> Result<(Arc<NativeCodingJob>, String, Known), String> {
    let Some(worker) = params.get("workerId").and_then(Value::as_str) else {
        return Err(wire::error(id, INVALID_PARAMS, "workerId is required"));
    };
    let missing = |words: &str| wire::error(id, RESOURCE_NOT_FOUND, words);
    let Some(agent) = session.children.agent_of(worker) else {
        return Err(missing(&format!("no worker named {worker}")));
    };
    let known = session
        .children
        .child_of(&agent)
        .ok_or_else(|| missing(&format!("no worker named {worker}")))?;
    let job = session
        .line
        .borrow()
        .run_job()
        .ok_or_else(|| missing("there are no workers"))?;
    Ok((job, agent, known))
}

fn review_json(review: &WorkerReview) -> Value {
    json!({
        "files": review.files.iter().map(|file| json!({
            "path": file.path, "added": file.added, "removed": file.removed,
        })).collect::<Vec<_>>(),
        "diff": review.diff,
        "truncated": review.truncated,
    })
}

/// The request the host answers: what applying would change, and whose it is.
fn request(session: &str, worker: &Known, review: &WorkerReview) -> Value {
    let paths: Vec<&str> = review.files.iter().map(|file| file.path.as_str()).collect();
    let title: String = one_line(&format!(
        "Apply {} file{} from {}: {}",
        paths.len(),
        if paths.len() == 1 { "" } else { "s" },
        worker.title,
        paths.join(", ")
    ))
    .chars()
    .take(TITLE_CHARS)
    .collect();
    let mut shown = review.diff.clone();
    let mut end = shown.len().min(ASK_DIFF_BYTES);
    while !shown.is_char_boundary(end) {
        end -= 1;
    }
    shown.truncate(end);
    json!({
        "sessionId": session,
        "toolCall": {
            "toolCallId": format!("team-apply-{}", worker.child),
            "title": title,
            "kind": "edit",
            "status": "pending",
            "content": [{"type": "content", "content": {"type": "text", "text": shown}}],
        },
        "options": permission::options(false),
        "_meta": {"saya": {"worker": {"id": worker.child, "label": worker.title}}},
    })
}

impl Server {
    /// Answers a request from a task of the session's own, beside the read
    /// loop, which must stay free to read the next frame.
    fn answer_later(self: &Rc<Self>, work: impl Future<Output = String> + 'static) {
        let server = Rc::clone(self);
        self.tasks.borrow_mut().spawn_local(async move {
            let frame = work.await;
            server.out.send(frame).await;
        });
    }

    pub(in crate::front::acp) fn team_review(
        self: &Rc<Self>,
        id: &Value,
        params: &Value,
    ) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let (job, agent, _) = match target(&session, id, params) {
            Ok(found) => found,
            Err(frame) => return Some(frame),
        };
        let id = id.clone();
        self.answer_later(async move {
            match job.team_review(&agent).await {
                Ok(review) => wire::response(&id, review_json(&review)),
                Err(error) => wire::error(&id, RESOURCE_NOT_FOUND, &error.to_string()),
            }
        });
        None
    }

    pub(in crate::front::acp) fn team_apply(
        self: &Rc<Self>,
        id: &Value,
        params: &Value,
    ) -> Option<String> {
        let session = match self.session_of(id, params) {
            Ok(session) => session,
            Err(frame) => return Some(frame),
        };
        let (job, agent, worker) = match target(&session, id, params) {
            Ok(found) => found,
            Err(frame) => return Some(frame),
        };
        let id = id.clone();
        self.answer_later(async move {
            let refuse = |words: &str| wire::error(&id, RESOURCE_NOT_FOUND, words);
            let review = match job.team_review(&agent).await {
                Ok(review) => review,
                Err(error) => return refuse(&error.to_string()),
            };
            let asked = request(&session.id, &worker, &review);
            let reply = session
                .front
                .peer
                .request("session/request_permission", asked)
                .await;
            let said = reply.map(|reply| permission::answer_of(&reply, false));
            if !matches!(said, Ok(Answer::Once)) {
                return refuse("applying the changes was declined, so nothing was applied");
            }
            match job.team_apply(&agent, &review).await {
                Ok(files) => wire::response(&id, json!({"applied": true, "files": files})),
                Err(error) => refuse(&error.to_string()),
            }
        });
        None
    }
}
