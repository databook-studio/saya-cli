//! The keymap: what one key press means to the model, in the state it is in.
//!
//! A press is read here and nowhere else, so the same key can mean different
//! things without the update growing a decision tree: Esc answers an open card
//! and otherwise stops a running turn, and Shift+Tab is refused outright while
//! a card waits — a mode switch the operator asked for mid-answer would leave
//! the question they were reading behind.
//!
//! The card owns the keyboard while it is open, on whichever seat has it: the
//! panel reads the answers when it is focused ([`super::cards_keys`]) and the
//! composer reads every printable key when it is (`Tab` moves between them), so
//! typing can never answer a call. A pane that owns the screen reads its keys in
//! [`super::overlay_keys`].
//!
//! Two of the composer's own keys open a pane rather than type: `Ctrl+K` opens
//! the command palette, and `?` — like `/` — opens it only while the composer is
//! empty, so a draft keeps the character it asked for (`02` §11).

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::cards_keys::{self, CardIntent};
use super::history_keys::{self, HistoryIntent};
use super::model::Model;
use super::overlay_keys;
use super::pick_keys;
use super::sessions_keys;
use crate::agent::tools::consent::Answer;

/// What the surface says when a mode switch is asked for over an open card.
/// The card asks for an answer first, and the wording says so.
pub(crate) const CARD_HOLDS_MODE: &str = "Shift+Tab ignored — answer the approval first";

/// What one press asks the model to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Intent {
    /// Put the character at the composer's end.
    Insert(char),
    /// Break the line: Alt+Enter, so a bare Enter stays "send".
    Newline,
    /// Remove the composer's last character.
    Backspace,
    /// Send the composer's text as a turn.
    Submit,
    /// Send the composed text into the running turn, to be read before its next
    /// model request (Ctrl+T). Enter keeps queueing it for the turn after.
    Steer,
    /// Drop the line held behind the running turn: Ctrl+G drops, never sends
    /// (`02` §7).
    DropQueued,
    /// Stop the turn in flight; the run stays open.
    CancelTurn,
    /// The first Esc puts it up; the second brings the last message back to
    /// the composer, for editing.
    EditLast,
    /// Answer the call the open card asks about with this.
    AnswerCard(Answer),
    /// Show the open card's whole body, or fold it back to its rows.
    ViewCard,
    /// Move the open card's body by this many rows; a negative count moves it
    /// up.
    ScrollCard(isize),
    /// Walk the answers the open card offers, a negative count moving up.
    FocusChoice(isize),
    /// Give the answer an arrow press pointed at, and nothing at all when none
    /// is pointed at.
    AnswerFocused,
    /// `Tab`: the keyboard moves between the composer and the open panel, so the
    /// panel answers only when it has it (UI3).
    ToggleSeat,
    /// Walk the mode cycle to its next member.
    CycleMode,
    /// Move the mode picker's selection one row up.
    ModeUp,
    /// Move the mode picker's selection one row down.
    ModeDown,
    /// State the mode the picker's selected row names.
    ModeSet,
    /// Close the picker without stating anything.
    ModeCancel,
    /// Open `02` §11's command palette (`Ctrl+K`, or `/` on an empty composer).
    OpenPalette,
    /// Open `02` §11's key sheet (`?` on an empty composer).
    OpenHelp,
    /// Add this character to the palette's query.
    PaletteInsert(char),
    /// Remove the palette's last query character.
    PaletteBackspace,
    /// Move the palette's selection one row up.
    PaletteUp,
    /// Move the palette's selection one row down.
    PaletteDown,
    /// Run the command the palette's selected row names.
    PaletteRun,
    /// Close the palette without running anything.
    PaletteClose,
    /// Open the changes pane: the files the last turn that wrote changed, with
    /// their diffs (UI5's `Ctrl+D`).
    OpenChanges,
    /// Walk the changes pane one row older.
    ChangesUp,
    /// Walk the changes pane one row newer.
    ChangesDown,
    /// Page the changes pane a screen up.
    ChangesPageUp,
    /// Page the changes pane a screen down.
    ChangesPageDown,
    /// Close the changes pane.
    ChangesClose,
    /// Switch the changes pane between the last turn and the whole session.
    ChangesToggle,
    /// Close the key sheet.
    HelpClose,
    /// Scroll the key sheet's body up one row.
    HelpUp,
    /// Scroll it down one row.
    HelpDown,
    /// Scroll it up a screen's worth.
    HelpPageUp,
    /// Scroll it down a screen's worth.
    HelpPageDown,
    /// Walk, search or leave the composer's input history (`02` §7): `Up`,
    /// `Down`, `Ctrl+R` and the keys the open search reads.
    History(history_keys::HistoryIntent),
    /// Put the path the `@` list points at in the composer, and close it: `Tab`
    /// and `Enter` while the list is open, never while a card has the seat.
    MentionAccept,
    /// Close the `@` list and keep the draft (`Esc`).
    MentionClose,
    /// Walk the `@` list one row, a negative count moving up.
    MentionMove(isize),
    /// Walk the block cursor one entry older (`02` §6).
    FocusUp,
    /// Walk the block cursor one entry newer.
    FocusDown,
    /// Expand the block the cursor holds, or fold it back.
    FocusExpand,
    /// Fold the block the cursor holds.
    FocusFold,
    /// Copy the focused entry's source text.
    FocusCopy,
    /// Show the prompt entry's inspector line, or take it away.
    FocusInspector,
    /// Show every step in full detail, or fold the transcript back to one
    /// compact line per step (`Ctrl+O`). The surface's own choice, not a
    /// block's: every turn answers it.
    ToggleDetail,
    /// Leave cursor mode.
    FocusLeave,
    /// Answer the workspace-trust question by binding the launch folder
    /// (`02` §9.4's `y`).
    TrustAccept,
    /// Answer it by continuing without a workspace (`02` §9.4's `n`).
    TrustDecline,
    /// Trust the package the open card names (`y`): fetch and pin its commit.
    PackageTrustAccept,
    /// Leave it unloaded (`n`, Esc).
    PackageTrustDecline,
    /// Walk, choose or leave the saved-session picker (`/sessions`, bare
    /// `/resume`): the picker's own keys, read by
    /// [`super::sessions_keys`].
    Sessions(sessions_keys::SessionsIntent),
    /// Walk, filter, choose or leave the `/model` and `/provider` picker: its
    /// own keys, read by [`super::pick_keys`].
    Pick(pick_keys::PickIntent),
    /// Say this instead of doing anything: the state the press met refuses it.
    Refused(&'static str),
    /// Open the background jobs drawer (`02` §8's `Ctrl+J`).
    OpenJobs,
    /// Move the drawer's selection one row up.
    JobsUp,
    /// Move the drawer's selection one row down.
    JobsDown,
    /// Show the selected job's detail.
    JobsOpen,
    /// Approve the selected job's call through the card it belongs on.
    JobsApprove,
    /// Ask before cancelling the selected job (`02` §8's `x`).
    JobsCancelAsk,
    /// Answer the confirm: the selected job is cancelled.
    JobsCancelYes,
    /// Answer the confirm: nothing is cancelled.
    JobsCancelNo,
    /// Close the drawer without stating anything.
    JobsClose,
}

/// What `key` means to `model` now, or nothing at all.
pub(crate) fn intent(model: &Model, key: KeyEvent) -> Option<Intent> {
    if let Some(overlay) = model.overlay() {
        return overlay_keys::key(model, overlay, key);
    }
    if model.card().is_some() {
        return card_key(model, key);
    }
    if model.in_cursor_mode() {
        return cursor_key(key);
    }
    // The open search owns the keys, exactly as a pane does: what the operator
    // types is what it is looking for, never text on the line behind it.
    if model.search().is_some() {
        return history_keys::search_key(key);
    }
    composer_key(model, key)
}

/// The card's keys, read by the seat that holds the keyboard (UI3): its own
/// answers (`cards_keys`) and the arrows when the panel has it, and the
/// composer's own keys when the composer does. `Tab` moves between them.
///
/// The one global key the panel refuses outright is the mode cycle: a mode
/// switched behind a call would leave the question being read behind.
fn card_key(model: &Model, key: KeyEvent) -> Option<Intent> {
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    match key.code {
        KeyCode::BackTab => Some(Intent::Refused(CARD_HOLDS_MODE)),
        KeyCode::Tab if shift => Some(Intent::Refused(CARD_HOLDS_MODE)),
        KeyCode::Tab => Some(Intent::ToggleSeat),
        _ if model.panel_focused() => panel_key(model, key),
        // The composer has the keyboard: a call can land mid-sentence, and the
        // line the operator was typing — `/job approve <id>` among them, which
        // is how a job's consent is given by name (`02` §8) — must still be
        // typeable and still be sent by Enter.
        _ => composer_fallback(model, key),
    }
}

/// What a press means to the panel that has the keyboard: its answers, `v`,
/// the arrows and the page keys — and nothing else at all. A label key the panel
/// has no answer for is dropped here rather than falling through to the
/// composer it disabled, so no letter ever leaks into a draft.
fn panel_key(model: &Model, key: KeyEvent) -> Option<Intent> {
    // Enter gives the answer an arrow press pointed at, and nothing when none
    // is: a press meant for the composer is never a consent.
    if key.code == KeyCode::Enter {
        return model.card_choice().map(|_| Intent::AnswerFocused);
    }
    match cards_keys::card_intent(model.card()?, key) {
        Some(CardIntent::Answer(answer)) => Some(Intent::AnswerCard(answer)),
        Some(CardIntent::View) => Some(Intent::ViewCard),
        Some(CardIntent::Scroll(rows)) => Some(Intent::ScrollCard(rows)),
        Some(CardIntent::Focus(step)) => Some(Intent::FocusChoice(step)),
        None => None,
    }
}

/// A press the card does not answer, read as the composer reads it — and only
/// as far as the line goes. `/` and `?` would open a pane over the call the
/// operator is being asked about, so they are the characters they were before
/// a pane existed; a pane's chord and every other key that would act on a
/// state the card is covering are not requests while it is open.
fn composer_fallback(model: &Model, key: KeyEvent) -> Option<Intent> {
    match composer_key(model, key) {
        Some(Intent::OpenPalette | Intent::OpenHelp) => match key.code {
            KeyCode::Char(character) => Some(Intent::Insert(character)),
            _ => None,
        },
        intent @ (Some(Intent::Insert(_)) | Some(Intent::Newline) | Some(Intent::Backspace))
        | intent @ Some(Intent::Submit) => intent,
        _ => None,
    }
}

/// The block cursor's keys (`02` §6): while it holds an entry it owns the
/// keyboard, so no press reaches the composer behind it. `Enter`/`→` expand the
/// block, `←` folds it, `c` copies it, `i` shows its provenance, and Esc leaves
/// cursor mode. `e` is deliberately none of them: exporting a result needs the
/// export unit (T16), so this release leaves it unbound rather than half-wired.
fn cursor_key(key: KeyEvent) -> Option<Intent> {
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Up if alt => Some(Intent::FocusUp),
        KeyCode::Down if alt => Some(Intent::FocusDown),
        KeyCode::Enter if !alt => Some(Intent::FocusExpand),
        KeyCode::Right => Some(Intent::FocusExpand),
        KeyCode::Left => Some(Intent::FocusFold),
        KeyCode::Char('c') if !ctrl && !alt => Some(Intent::FocusCopy),
        KeyCode::Char('i') if !ctrl && !alt => Some(Intent::FocusInspector),
        // The detail key is the surface's, not a block's, so it answers from
        // the cursor as well: an operator reading one block can still open
        // every step's words without leaving it (`02` §3.2).
        KeyCode::Char('o') if ctrl => Some(Intent::ToggleDetail),
        KeyCode::Esc => Some(Intent::FocusLeave),
        _ => None,
    }
}

/// The composer's keys.
fn composer_key(model: &Model, key: KeyEvent) -> Option<Intent> {
    let modifiers = key.modifiers;
    let alt = modifiers.contains(KeyModifiers::ALT);
    let ctrl = modifiers.contains(KeyModifiers::CONTROL);
    // The open `@` list reads the keys that choose from it, and nothing else:
    // every other press is the composer's own, so typing narrows the list and
    // `Tab` inserts only while the list is open. A card is read before this
    // ([`card_key`]), so `Tab` is the seat toggle whenever one is open.
    if model.mention().is_some() {
        match key.code {
            KeyCode::Esc => return Some(Intent::MentionClose),
            KeyCode::Tab | KeyCode::Enter if !alt && !ctrl => return Some(Intent::MentionAccept),
            KeyCode::Up if !alt => return Some(Intent::MentionMove(-1)),
            KeyCode::Down if !alt => return Some(Intent::MentionMove(1)),
            _ => {}
        }
    }
    match key.code {
        // The cursor is how a block is reached without a mouse: Alt+↑/↓ from the
        // composer takes it, and from no seat it lands on the newest entry.
        KeyCode::Up if alt => Some(Intent::FocusUp),
        KeyCode::Down if alt => Some(Intent::FocusDown),
        // The input history is the composer's own (`02` §7): `↑`/`↓` walk the
        // ring today's surface keeps, and `Ctrl+R` searches it.
        KeyCode::Up => Some(Intent::History(HistoryIntent::Previous)),
        KeyCode::Down => Some(Intent::History(HistoryIntent::Next)),
        KeyCode::Char('r') if ctrl => Some(Intent::History(HistoryIntent::Search)),
        KeyCode::Enter if alt => Some(Intent::Newline),
        KeyCode::Enter if !ctrl => Some(Intent::Submit),
        // Only a held line can be dropped; with nothing queued the press is
        // not a request at all.
        KeyCode::Char('g') if ctrl && model.queued().is_some() => Some(Intent::DropQueued),
        // Steering reaches only a turn that runs: with none, the press is not a
        // request. Ctrl+Enter does not reach the app in common terminals and
        // Alt+Enter is the newline, so the chord is a letter: Ctrl+T, free in
        // the keymap and delivered as one byte everywhere.
        KeyCode::Char('t') if ctrl && model.is_busy() => Some(Intent::Steer),
        KeyCode::BackTab => Some(Intent::CycleMode),
        KeyCode::Tab if modifiers.contains(KeyModifiers::SHIFT) => Some(Intent::CycleMode),
        // The jobs drawer has a chord of its own, so no word of a message has to
        // give up its `j` (`02` §8).
        KeyCode::Char('j') if ctrl => Some(Intent::OpenJobs),
        // The changes pane's chord (UI5): offered only when the last turn that
        // wrote changed a file, so the key is not a request with nothing behind
        // it — and `d` on its own stays a letter.
        KeyCode::Char('d') if ctrl && model.has_changes() => Some(Intent::OpenChanges),
        // `02` §11's two panes: the palette has a chord, and both it and the key
        // sheet open from `/` and `?` only while the composer holds nothing — a
        // draft keeps the character it asked for.
        KeyCode::Char('k') if ctrl => Some(Intent::OpenPalette),
        // `Ctrl+O` opens or folds the transcript's detail: the one key that
        // says what the folded steps ran, from the composer and from the
        // cursor (`02` §3.2).
        KeyCode::Char('o') if ctrl => Some(Intent::ToggleDetail),
        KeyCode::Char('/') if !ctrl && !alt && model.composer().is_empty() => {
            Some(Intent::OpenPalette)
        }
        KeyCode::Char('?') if !ctrl && !alt && model.composer().is_empty() => {
            Some(Intent::OpenHelp)
        }
        KeyCode::Esc if model.is_busy() => Some(Intent::CancelTurn),
        KeyCode::Esc if model.composer().is_empty() => Some(Intent::EditLast),
        KeyCode::Backspace => Some(Intent::Backspace),
        KeyCode::Char(character) if !ctrl && !alt => Some(Intent::Insert(character)),
        _ => None,
    }
}
