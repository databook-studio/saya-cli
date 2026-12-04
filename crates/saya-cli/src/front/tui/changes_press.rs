//! The changes pane's keys, carried out (UI5): opening it on the files the last
//! turn that wrote changed, walking it a row or a page at a time, and closing it.
//!
//! One module per pane's presses, the shape [`super::jobs`] and
//! [`super::overlay_press`] keep: `update.rs` decides which pane a press belongs
//! to and this decides what the pane does with it, so the two never grow into one
//! decision tree.

use super::keys::Intent;
use super::model::Model;
use super::msg::Cmd;
use crate::commands::recovery::RecoveryCommand;
use crate::slash::SlashCommand;

/// How many rows one page of the pane walks: its asked rows, less its two
/// borders and its hint row.
pub(crate) const PAGE: isize = 9;

/// Whether `intent` is one the changes pane answers: `update.rs` asks this and
/// hands the press over, so the list of the pane's keys is one list.
pub(crate) fn handles(intent: Intent) -> bool {
    matches!(
        intent,
        Intent::OpenChanges
            | Intent::ChangesUp
            | Intent::ChangesDown
            | Intent::ChangesPageUp
            | Intent::ChangesPageDown
            | Intent::ChangesClose
    )
}

/// Switches the pane between the last turn and the whole session. The session
/// view is read afresh each time, by the one operation `/diff` runs.
pub(crate) fn toggle(model: &mut Model, cmds: &mut Vec<Cmd>) {
    let Some(changes) = model.changes() else {
        return;
    };
    if changes.session.is_some() {
        model.open_changes();
        return;
    }
    cmds.push(Cmd::Op(SlashCommand::Recovery(
        RecoveryCommand::SessionDiff,
    )));
}

/// Carries out one press the changes pane owns.
pub(crate) fn press(model: &mut Model, intent: Intent) {
    match intent {
        Intent::OpenChanges => model.open_changes(),
        Intent::ChangesUp => model.scroll_changes(-1),
        Intent::ChangesDown => model.scroll_changes(1),
        Intent::ChangesPageUp => model.scroll_changes(-PAGE),
        Intent::ChangesPageDown => model.scroll_changes(PAGE),
        Intent::ChangesClose => model.close_overlay(),
        // The pane answers these six and nothing else; the update routes no
        // other press here.
        _ => {}
    }
}
