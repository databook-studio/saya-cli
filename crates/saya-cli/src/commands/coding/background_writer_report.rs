//! What a writing background helper reports: the changes its checkout holds,
//! how to review and apply them, and the result body the queue carries.

use super::super::background::writer_state::{Changes, MAX_LISTED_PATHS, file_count};
use super::super::task_merge_record::{ChildSummary, cap_summary};
use super::super::{NativeCodingJob, checkout_changes, read_root_checkout, verify_root_checkout};
use saya_agent::CancellationToken;
use saya_types::{AgentId, CodingResultOutcome, JobId};
use serde_json::{Value, json};

/// What the writer's checkout holds now against the snapshot it was cut from.
/// Read under a token of its own: a writer stopped on purpose has a cancelled
/// job token, and its partial changes are exactly what must still be listed.
pub(super) async fn writer_changes(job: &NativeCodingJob) -> Changes {
    let fresh = CancellationToken::new();
    let Ok(Some(id)) = read_root_checkout(&job.records) else {
        return Changes::default();
    };
    let Ok(ownership) = job.ownership(&id) else {
        return Changes::default();
    };
    let Ok(verified) = verify_root_checkout(&ownership, &fresh).await else {
        return Changes::default();
    };
    let checkout = Some(verified.path().as_str().to_owned());
    let listed = match job.application.checkout_ignored_paths(&verified).await {
        Ok(ignored) => checkout_changes(&job.application.artifacts, &verified, &ignored, &fresh),
        Err(error) => Err(error),
    };
    let Ok(changes) = listed else {
        return Changes {
            checkout,
            ..Changes::default()
        };
    };
    Changes {
        files: changes.len(),
        paths: changes
            .into_iter()
            .take(MAX_LISTED_PATHS)
            .map(|change| change.path)
            .collect(),
        checkout,
    }
}

/// The review command a writer's changes are brought in through.
pub(in crate::commands::coding) fn review_command(job: &JobId) -> String {
    format!("/job review {job} {job}-review --approve")
}

/// What the helper's result and the session's end say about its changes, and
/// how to bring them in. The apply command needs the digest `review` prints,
/// so it is named by its shape.
pub(super) fn changes_text(job: &JobId, changes: &Changes) -> String {
    let more = changes.files.saturating_sub(changes.paths.len());
    let mut listed = changes.paths.join(", ");
    if more > 0 {
        listed.push_str(&format!(" (+{more} more)"));
    }
    format!(
        "{} changed in the helper's own checkout (job {job}): {listed}. \
         Your folder is unchanged and nothing is applied automatically. \
         Review: {}; then apply the reviewed candidate with \
         `/job apply {job} {job}-review --source-sha256 <digest review printed> --approve`.",
        file_count(changes.files),
        review_command(job),
    )
}

/// The result body a writer queues: the usual summary object, whose
/// `summary` also carries the changes, plus the changes as data.
pub(super) fn writer_body(
    agent: &AgentId,
    job: &JobId,
    done: bool,
    class: Option<String>,
    answer: &str,
    changes: &Changes,
    tail: Value,
) -> String {
    let (mut summary, summary_truncated) = cap_summary(answer);
    if changes.files > 0 {
        summary.push_str("\n\n");
        summary.push_str(&changes_text(job, changes));
    }
    let record = ChildSummary {
        agent: agent.clone(),
        outcome: if done {
            CodingResultOutcome::Completed
        } else {
            CodingResultOutcome::Failed
        },
        failure_class: None,
        summary,
        summary_truncated,
        assignment_added: Vec::new(),
        authority: "none",
    };
    let mut body = serde_json::to_value(&record).unwrap_or_default();
    if let Some(class) = class {
        body["failure_class"] = json!(class);
    }
    body["tail"] = tail;
    body["changes"] = json!({
        "files": changes.files,
        "paths": changes.paths,
        "paths_truncated": changes.files > changes.paths.len(),
        "checkout": changes.checkout,
        "job": job.as_str(),
    });
    body.to_string()
}
