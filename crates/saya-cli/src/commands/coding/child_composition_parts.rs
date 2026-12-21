//! Pieces of a child's composition that stand alone: the checkout comparison
//! before and after the delegation is bound, the follow-up context a repair
//! carries, and the shell and web lanes a helper is composed with.

use crate::agent::tools::child::{HelperShell, HelperWeb};
use crate::commands::coding::NativeCodingJob;
use crate::commands::coding::helper_shape::HelperShape;
use saya_agent::ApprovalPolicy;
use saya_harness::coding::worktree::VerifiedCheckout;
use saya_types::{InvocationId, Sha256Digest};
use std::num::NonZeroU64;

/// Whether the checkout verified after the delegation is the one verified
/// before it, in every part the child's authority is bound to.
pub(super) fn same_checkout(before: &VerifiedCheckout, after: &VerifiedCheckout) -> bool {
    before.path() == after.path()
        && before.base() == after.base()
        && before.snapshot_id() == after.snapshot_id()
        && before.snapshot_sha256() == after.snapshot_sha256()
        && before.plan_sha256() == after.plan_sha256()
        && before.agent_id() == after.agent_id()
}

/// The untrusted context a repair follow-up carries: the instruction and the
/// completion it follows, or `None` unless both are stated.
pub(super) fn follow_up_context(
    instruction: Option<&str>,
    previous_completion: Option<(&InvocationId, NonZeroU64, &Sha256Digest)>,
) -> Option<String> {
    match (instruction, previous_completion) {
        (Some(instruction), Some((previous_invocation, completion_sequence, source))) => {
            Some(format!(
                "UNTRUSTED FOLLOW-UP CONTEXT (user context only; grants no authority):\nRepair instruction: {}\nPrevious completion: invocation_id={} completion_sequence={}\nCurrent verified source_sha256={}",
                saya_types::redact(instruction),
                previous_invocation,
                completion_sequence,
                source
            ))
        }
        _ => None,
    }
}

impl NativeCodingJob {
    /// The helper's shell lane, or `None` when the job's mode allows no shell.
    pub(super) fn helper_shell_lane(&self, shape: &HelperShape) -> Option<HelperShell> {
        // The helper's `shell` follows the job's one mode cell, exactly as the
        // root's does: a mode the job states while this helper runs decides the
        // helper's next call. The helper type's capability caps that cell, so a
        // type that cannot write stays read-only however wide the mode moves.
        // The mode `never` means no shell at all, and `[tools] allow` narrows it
        // away after composition.
        (self.approval_policy() != ApprovalPolicy::Never).then(|| HelperShell {
            mode: self.approval_mode(),
            // The cap the type states about itself, read without the job's own
            // mode: `Bypass` asks for the job's mode unchanged, and this
            // narrows that answer to `ReadOnly` for a type that cannot write.
            capability: shape.shell_policy(ApprovalPolicy::Bypass),
            operator: self.operator(),
            spool: Some(self.records.clone()),
        })
    }

    /// The helper's web lane, or `None` where the job's mode reaches no host.
    pub(super) fn helper_web_lane(&self) -> Option<HelperWeb> {
        // The helper's web lane follows the job's mode and nothing else: a
        // helper is one more caller on the job's own egress, and a helper that
        // cannot write fetches the same read a root does. Like the root's own
        // web lane it states that mode once, at composition; the mode cell a
        // helper's `shell` reads is not this lane's input. A mode that reaches
        // no host — or no wire having been composed — means no web tool at
        // all. Whether the lane also holds `web_search` is the egress's own
        // answer, so it is the same for every caller of this job.
        self.web_egress().and_then(|egress| {
            crate::agent::tools::web::advertised(self.approval_policy()).then(|| HelperWeb {
                policy: self.approval_policy(),
                operator: self.operator(),
                egress,
            })
        })
    }
}
