//! The review posture's own contract: read-only for the turn, the held mode
//! back afterwards on every way out, and no widening of a narrower cell.

use super::*;
use saya_agent::ApprovalPolicy;

fn cell(mode: ApprovalPolicy) -> ModeCell {
    ModeCell::new(mode)
}

/// Entering states read-only on the run's one cell, and dropping gives back
/// exactly what it held — for each consent posture a session may be in.
#[test]
fn the_cell_is_read_only_during_and_restored_after() {
    for held in [
        ApprovalPolicy::Ask,
        ApprovalPolicy::AcceptEdits,
        ApprovalPolicy::Bypass,
        ApprovalPolicy::ReadOnly,
    ] {
        let cell = cell(held);
        let guard = ReviewPosture::enter(&cell).expect("a switchable cell");
        assert_eq!(cell.get(), ApprovalPolicy::ReadOnly, "from {held:?}");
        drop(guard);
        assert_eq!(cell.get(), held, "restored to {held:?}");
    }
}

/// A turn that fails or is stopped unwinds past the guard: the mode is back.
#[test]
fn a_panicking_turn_still_restores_the_mode() {
    let cell = cell(ApprovalPolicy::AcceptEdits);
    let inner = cell.clone();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _guard = ReviewPosture::enter(&inner).expect("switchable");
        panic!("the turn failed");
    }));
    assert!(result.is_err());
    assert_eq!(cell.get(), ApprovalPolicy::AcceptEdits);
}

/// A cell already narrower than read-only is never widened, and comes back as
/// it was.
#[test]
fn a_never_cell_is_not_widened() {
    let cell = cell(ApprovalPolicy::Never);
    let guard = ReviewPosture::enter(&cell).expect("switchable");
    assert_eq!(cell.get(), ApprovalPolicy::Never);
    drop(guard);
    assert_eq!(cell.get(), ApprovalPolicy::Never);
}

/// A mode the operator states during the review is theirs: the guard does not
/// overwrite it on the way out.
#[test]
fn a_mode_stated_during_the_review_stands() {
    let cell = cell(ApprovalPolicy::Ask);
    let guard = ReviewPosture::enter(&cell).expect("switchable");
    cell.set(ApprovalPolicy::AcceptEdits).expect("switchable");
    drop(guard);
    assert_eq!(cell.get(), ApprovalPolicy::AcceptEdits);
}

/// A frozen cell cannot be narrowed, so the review refuses rather than run
/// unrestricted, and the cell is untouched.
#[test]
fn a_frozen_cell_refuses_the_review() {
    let cell = cell(ApprovalPolicy::Ask);
    cell.freeze_at(ApprovalPolicy::Ask);
    let refusal = ReviewPosture::enter(&cell).err().expect("refused");
    assert_eq!(refusal, FROZEN);
    assert_eq!(cell.get(), ApprovalPolicy::Ask);
}

/// The review flag the provider chain reads is raised for the turn and dropped
/// on every way out, even when the cell was left as it was.
#[test]
fn the_review_flag_is_raised_for_the_turn_and_dropped_after() {
    for held in [ApprovalPolicy::Ask, ApprovalPolicy::Never] {
        let cell = cell(held);
        let flag = cell.review_flag();
        assert!(!flag.load(std::sync::atomic::Ordering::Acquire));
        let guard = ReviewPosture::enter(&cell).expect("switchable");
        assert!(flag.load(std::sync::atomic::Ordering::Acquire), "{held:?}");
        drop(guard);
        assert!(!flag.load(std::sync::atomic::Ordering::Acquire), "{held:?}");
    }
}

/// A capped view of the cell shares the flag, so a chain composed over any
/// view of the run's cell sees the review.
#[test]
fn a_capped_view_shares_the_review_flag() {
    let cell = cell(ApprovalPolicy::Ask);
    let view = cell.capped_at(ApprovalPolicy::ReadOnly);
    let _guard = ReviewPosture::enter(&cell).expect("switchable");
    assert!(
        view.review_flag()
            .load(std::sync::atomic::Ordering::Acquire)
    );
}
