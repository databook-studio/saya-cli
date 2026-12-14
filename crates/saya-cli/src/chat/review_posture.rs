//! The posture a `/review` turn runs under, and its return.
//!
//! The session's `plan` mode states `read-only` on the run's one cell (the
//! posture its own words name), never over a cell already narrower. A review
//! turn states the same posture for that turn alone: [`ReviewPosture::enter`]
//! states it, and dropping the guard — after a success, a failure, a cancel or
//! a panic — gives the cell back what it held, unless the operator moved the
//! mode meanwhile, in which case their word stands.

use std::sync::atomic::Ordering;

use saya_agent::ApprovalPolicy;

use crate::agent::tools::shell_policy::ModeCell;
use crate::interactive::session::permissions::mode;

/// The refusal a frozen cell gives: a run whose approval is fixed cannot be
/// narrowed for one turn, and an unrestricted review would break the promise.
pub(crate) const FROZEN: &str = "/review cannot run here: this session's approval policy is fixed, so it cannot be made read-only for the turn";

/// A cell held at its review posture until dropped.
#[must_use = "dropping the guard is what restores the mode"]
pub(crate) struct ReviewPosture {
    cell: ModeCell,
    /// What the cell held before the review.
    held: ApprovalPolicy,
    /// What the review stated on it.
    stated: ApprovalPolicy,
}

impl ReviewPosture {
    /// A guard over a cell that needed no change.
    fn unchanged(cell: &ModeCell, held: ApprovalPolicy) -> Self {
        cell.review_flag().store(true, Ordering::Release);
        Self {
            cell: cell.clone(),
            held,
            stated: held,
        }
    }

    /// States the review posture on `cell`, or says why it cannot.
    pub(crate) fn enter(cell: &ModeCell) -> Result<Self, &'static str> {
        let held = cell.get();
        // `plan` states `read-only`, never over a cell already narrower: the
        // review turn takes exactly that posture, so it is not a second rule.
        let Some(posture) = mode::stated_posture(None, held) else {
            return Ok(Self::unchanged(cell, held));
        };
        if held != posture && cell.set(posture).is_err() {
            return Err(FROZEN);
        }
        cell.review_flag().store(true, Ordering::Release);
        Ok(Self {
            cell: cell.clone(),
            held,
            stated: posture,
        })
    }
}

impl Drop for ReviewPosture {
    fn drop(&mut self) {
        self.cell.review_flag().store(false, Ordering::Release);
        // The operator may have stated another mode during the turn; theirs
        // stands. A frozen cell never changed, so there is nothing to give back.
        if self.cell.get() == self.stated && self.held != self.stated {
            let _ = self.cell.set(self.held);
        }
    }
}

#[cfg(test)]
#[path = "review_posture_tests.rs"]
mod tests;
