//! The `/model` and `/provider` picker's keys.
//!
//! The pane's list, filter and choice are [`crate::front::tui::view::pick::PickPane`]'s;
//! this module is what one press means to them and what leaves the surface.
//! `↵` hands the runtime the typed command the row stands for, so a pick is the
//! command, never a second way to change the model or the provider.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::keys::Intent;
use super::model::Model;
use super::msg::Cmd;
use super::view::pick::PickPane;

/// What one picker key asks the surface to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickIntent {
    /// Move the selection one row up.
    Up,
    /// Move the selection one row down.
    Down,
    /// Add one character to the filter.
    Type(char),
    /// Take the filter's last character back.
    Backspace,
    /// Apply the selected row.
    Choose,
    /// Close the pane.
    Close,
}

/// The picker's keys: ↑↓ walk the rows, a character narrows the list,
/// Backspace takes one back, `↵` applies the row and Esc closes the pane.
pub(crate) fn key(key: KeyEvent) -> Option<Intent> {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let action = match key.code {
        KeyCode::Up => PickIntent::Up,
        KeyCode::Down => PickIntent::Down,
        KeyCode::Enter if !key.modifiers.contains(KeyModifiers::ALT) => PickIntent::Choose,
        KeyCode::Esc => PickIntent::Close,
        KeyCode::Backspace => PickIntent::Backspace,
        KeyCode::Char(character) if !control => PickIntent::Type(character),
        _ => return None,
    };
    Some(Intent::Pick(action))
}

/// Carries one picker key out: only `↵` leaves the surface, as the typed
/// command; a row that stands for none (a provider filter that matched nothing)
/// keeps the pane open.
pub(crate) fn press(model: &mut Model, action: PickIntent, cmds: &mut Vec<Cmd>) {
    match action {
        PickIntent::Up => walk(model, PickPane::up),
        PickIntent::Down => walk(model, PickPane::down),
        PickIntent::Type(character) => walk(model, |pane| pane.type_char(character)),
        PickIntent::Backspace => walk(model, PickPane::backspace),
        PickIntent::Choose => {
            if let Some(command) = model.pick_pane().and_then(PickPane::chosen) {
                model.close_overlay();
                cmds.push(Cmd::Op(command));
            }
        }
        PickIntent::Close => model.close_overlay(),
    }
}

/// Walks the pane with `step`, and does nothing at all when it is not open.
fn walk(model: &mut Model, step: impl FnOnce(&mut PickPane)) {
    if let Some(pane) = model.pick_pane_mut() {
        step(pane);
    }
}
