//! A writing worker's changes, reviewed and applied: the operations the
//! editor protocol's `_saya/team/review` and `_saya/team/apply` and the `/job
//! review` and `/job apply` verbs share. The changes stay in the worker's own
//! checkout until the person says yes; applying goes through the job's own
//! staleness check, so a folder that moved since the review is never overwritten.

use saya_types::AgentId;
use serde_json::Value;

use crate::cli::CodingCommand;
use crate::commands::coding::{CodingError, NativeCodingJob, dispatch_coding};

/// The most bytes of diff a review states.
pub(crate) const MAX_DIFF_BYTES: usize = 256 * 1024;

/// One file of a review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileChange {
    pub(crate) path: String,
    pub(crate) added: usize,
    pub(crate) removed: usize,
}

/// What a writing worker's checkout holds against the folder it was cut from.
#[derive(Clone, Debug)]
pub(crate) struct WorkerReview {
    pub(crate) files: Vec<FileChange>,
    pub(crate) diff: String,
    pub(crate) truncated: bool,
    job: String,
    candidate: String,
    digest: String,
}

/// Why a review or an apply did not happen, in the words the asker reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReviewError {
    Unknown(String),
    Running(String),
    NothingToReview(String),
    Stale,
    Failed(String),
}

impl std::fmt::Display for ReviewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(name) => write!(f, "no worker named {name}"),
            Self::Running(name) => {
                write!(
                    f,
                    "{name} is still running: review its changes once it has finished"
                )
            }
            Self::NothingToReview(name) => write!(
                f,
                "{name} has no changes to review: it has no checkout of its own, or changed nothing"
            ),
            Self::Stale => write!(
                f,
                "the changes moved since they were reviewed, so nothing was applied: review them again"
            ),
            Self::Failed(why) => write!(f, "the changes could not be {why}"),
        }
    }
}

impl NativeCodingJob {
    /// Reads worker `agent`'s changes: the files with their counts and the
    /// bounded diff. Asking again reads the same checkout again.
    pub(crate) async fn team_review(&self, agent: &str) -> Result<WorkerReview, ReviewError> {
        let unknown = || ReviewError::Unknown(agent.to_owned());
        let view = self.handles.team().worker(agent).ok_or_else(unknown)?;
        if view.status.is_live() {
            return Err(ReviewError::Running(agent.to_owned()));
        }
        let id = AgentId::parse(agent).map_err(|_| unknown())?;
        let nothing = || ReviewError::NothingToReview(agent.to_owned());
        let job = self.background.writer_job(&id).ok_or_else(nothing)?;
        if !self
            .background
            .changes_of(&id)
            .is_some_and(|changes| changes.files > 0)
        {
            return Err(nothing());
        }
        let application = self
            .background
            .writer_application(&id)
            .ok_or_else(nothing)?;
        let candidate = format!("{job}-review");
        let command = |existing: bool| {
            let (id, candidate, approve) = (job.to_string(), candidate.clone(), true);
            if existing {
                CodingCommand::ReviewExisting {
                    id,
                    candidate,
                    approve,
                }
            } else {
                CodingCommand::Review {
                    id,
                    candidate,
                    approve,
                }
            }
        };
        // The first review makes the candidate; a later one reads it again.
        let preview = match dispatch_coding(&application, command(false)).await {
            Ok(preview) => preview,
            Err(first) => dispatch_coding(&application, command(true))
                .await
                .map_err(|_| ReviewError::Failed(format!("reviewed: {first}")))?,
        };
        read(&preview, job.as_str(), &candidate)
            .ok_or_else(|| ReviewError::Failed("read after the review".to_owned()))
    }

    /// Applies a review the person approved: the worker's files land in the
    /// folder, which they were checked against just now.
    pub(crate) async fn team_apply(
        &self,
        agent: &str,
        review: &WorkerReview,
    ) -> Result<Vec<String>, ReviewError> {
        let application = AgentId::parse(agent)
            .ok()
            .and_then(|id| self.background.writer_application(&id))
            .ok_or_else(|| ReviewError::NothingToReview(agent.to_owned()))?;
        let command = CodingCommand::Apply {
            id: review.job.clone(),
            candidate: review.candidate.clone(),
            source_sha256: review.digest.clone(),
            approve: true,
        };
        match dispatch_coding(&application, command).await {
            Ok(_) => {
                self.handles.team().set_changes(agent, Vec::new());
                Ok(review.files.iter().map(|file| file.path.clone()).collect())
            }
            Err(CodingError::StaleReview) => Err(ReviewError::Stale),
            Err(error) => Err(ReviewError::Failed(format!("applied: {error}"))),
        }
    }
}

/// The review a job's preview states: the files, each with the lines it adds
/// and takes away, and the diff, bounded.
fn read(preview: &Value, job: &str, candidate: &str) -> Option<WorkerReview> {
    let digest = preview["source_sha256"].as_str()?.to_owned();
    let sides = preview["diff"]["files"].as_array()?;
    let side = |path: &str| sides.iter().find(|file| file["path"] == path);
    let mut truncated = preview["changes_truncated"].as_bool().unwrap_or(false)
        || preview["diff"]["total_files"].as_u64().unwrap_or(0) > sides.len() as u64;
    let (mut files, mut diff) = (Vec::new(), String::new());
    for change in preview["changes"].as_array()? {
        let path = change["path"].as_str()?.to_owned();
        let Some(file) = side(&path) else {
            truncated = true;
            files.push(FileChange {
                path,
                added: 0,
                removed: 0,
            });
            continue;
        };
        truncated |= file["content_complete"] != true;
        let text = |key: &str| file[key].as_str().unwrap_or_default().to_owned();
        let change = crate::change_diff::between(&text("before"), &text("after"));
        diff.push_str(&format!("--- a/{path}\n+++ b/{path}\n"));
        for row in &change.rows {
            diff.push_str(row);
            diff.push('\n');
        }
        files.push(FileChange {
            path,
            added: change.added,
            removed: change.removed,
        });
    }
    if diff.len() > MAX_DIFF_BYTES {
        let mut end = MAX_DIFF_BYTES;
        while !diff.is_char_boundary(end) {
            end -= 1;
        }
        diff.truncate(end);
        truncated = true;
    }
    Some(WorkerReview {
        files,
        diff: saya_types::redact(&diff),
        truncated,
        job: job.to_owned(),
        candidate: candidate.to_owned(),
        digest,
    })
}
