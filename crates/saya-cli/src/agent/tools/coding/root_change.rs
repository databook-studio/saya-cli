//! Tells the configured `[job.check]` that a shell call or a helper changed
//! files. The root's own edit tools mark the check themselves; these two
//! can write the folder without saying what, so the working tree's fingerprint
//! is read before and after the call and the check is owed only if it moved.
//! Nothing is read unless a check is configured, and nothing in a mode that
//! cannot write.

use saya_agent::ApprovalPolicy;

use crate::commands::coding::NativeCodingJob;

/// Whether a call may write the folder without the root's edit tools: the
/// shell and the helpers.
fn may_write_unseen(name: &str) -> bool {
    name == "helpers" || crate::agent::tools::workspace::canonical_name(name) == "shell"
}

/// The fingerprint before the call, when the call could change files unseen
/// and a check is there to owe.
pub(crate) async fn before(job: &NativeCodingJob, name: &str) -> Option<u64> {
    if !may_write_unseen(name) {
        return None;
    }
    let root = job.check_root()?;
    if matches!(
        job.approval_mode().get(),
        ApprovalPolicy::ReadOnly | ApprovalPolicy::Never
    ) {
        return None;
    }
    job.worktree_stamp(root).await
}

/// Owes the check when the fingerprint moved.
pub(crate) async fn after(job: &NativeCodingJob, before: Option<u64>) {
    let (Some(before), Some(root)) = (before, job.check_root()) else {
        return;
    };
    if job
        .worktree_stamp(root)
        .await
        .is_some_and(|now| now != before)
    {
        job.note_root_edit();
    }
}
