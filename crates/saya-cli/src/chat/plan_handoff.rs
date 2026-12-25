//! What an approved plan is followed by: the turn that carries it out. One
//! place for the words, whichever surface asked for the approval.

/// What the saved chat records for the turn: the person's approval, marked as
/// such rather than as words they typed.
pub(crate) const APPROVED: &str = "[Plan approved]";

/// What the model is asked in that turn.
pub(crate) const CARRY_OUT: &str = "I approved the plan above. Carry it out now.";
