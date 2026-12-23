//! The new TUI's model: everything the surface owns between two messages.
//!
//! One owner of state, as the Elm shape of the front needs: the conversation
//! the view model folds, the composer's text, the call the operator has to
//! answer, the mode in force and the one message a running turn holds behind
//! it. Plain data — no terminal, no widget, and a clock it is handed rather
//! than read — so a test can drive a whole session by hand ([`super::update`]).

use std::time::Instant;

use saya_agent::PermissionMode;

use super::focus::EntryPath;
use super::model_card::Seat;
use super::model_edit::Edit;
use super::model_history::Search;
use super::model_mention::{Mention, MentionCache};
use super::model_overlay::Overlay;
use super::notify::Notify;
use super::view::jobs::Drawer;
use crate::chat::Question;
use crate::front::tui::view::Meters;
use crate::front::tui::view::Toast;
use crate::front::{TranscriptView, TurnView};
use crate::interactive::tui::History;

/// The surface's whole state between two messages.
#[derive(Debug, Default)]
pub(crate) struct Model {
    /// The conversation, as the turn view model holds it.
    pub(crate) transcript: TranscriptView,
    /// The composer's text: what Enter sends, and the only thing typing moves.
    pub(crate) composer: String,
    /// The call the operator has been asked and has not answered. One card at
    /// a time: the operator serialises its asks, so a second waits its turn.
    pub(crate) card: Option<Question>,
    /// The calls that arrived while a card was open, oldest first: they take the
    /// card in that order as it is answered (T9/A5 — a job's ask queues behind
    /// the session's and never replaces it).
    pub(crate) held: Vec<Question>,
    /// Background helpers' asks that arrived while the operator was typing or
    /// a card was open: they take the card at the next free moment.
    pub(crate) deferred: Vec<Question>,
    /// The run's jobs, as the job plumbing reports them (`02` §8): the drawer's
    /// rows, kept current whether or not the drawer is open.
    pub(crate) jobs: Drawer,
    /// The answer the operator's arrows point at while a card is open: `None`
    /// until an arrow press lands on the first answer, and `None` again as soon
    /// as a character is typed — the composer's Enter must never become a
    /// consent by accident.
    pub(crate) card_choice: Option<usize>,
    /// Which seat holds the keyboard while a card is open (UI3): the panel
    /// answers only when it has it, and typing is never an answer.
    pub(crate) seat: Seat,
    /// The injected clock's last reading: taken at the message being folded,
    /// never read here (a test turns it by hand).
    pub(crate) now: Option<Instant>,
    /// The reading the last key press was folded at, so a call that opens while
    /// the operator is typing leaves the keyboard where their hands are.
    pub(crate) typed_at: Option<Instant>,
    /// The mode the run's next call reads, and whether this process allows
    /// `bypass` at all — the key cycle skips what the configuration withholds.
    pub(crate) mode: PermissionMode,
    pub(crate) allow_bypass: bool,
    /// Whether a turn is running.
    pub(crate) busy: bool,
    /// The database the run is connected to, if one is: the composer's idle
    /// placeholder asks about it by name (`02` §7, §9.3).
    pub(crate) database: Option<String>,
    /// The model the session talks to now, when a command has restated it: the
    /// status row names this rather than the model the launch resolved.
    pub(crate) model_name: Option<String>,
    /// What the last request left of the window and what the session has cost
    /// so far, as the run reported them: the row's one meter segment.
    pub(crate) meters: Meters,
    /// Whether the run is paused at a stop the operator can continue from.
    pub(crate) paused: bool,
    /// Whether this surface is a read-only record of an older (0.5.0) session:
    /// the transcript is shown, and the next message starts a new run.
    pub(crate) read_only_record: bool,
    /// The one message a running turn holds behind it. One deep: the
    /// operator's last word wins, and a message it displaces is reported.
    pub(crate) queued: Option<String>,
    /// The messages steered into the running turn that the loop has not yet
    /// said it delivered, oldest first: delivered ones leave from the front,
    /// and what is left when the turn ends is sent as the next turn.
    pub(crate) steered: Vec<String>,
    /// The composer's submitted lines, as today's surface keeps them: the ring
    /// `Up`/`Down` walk, persisted to the `input_history` file, redacting
    /// `--param` values on the way in (`02` §7).
    pub(crate) history: History,
    /// The reverse search `Ctrl+R` opens over the ring, while it is open.
    pub(crate) search: Option<Search>,
    /// The `@` list the composer is offering, while it is open: the workspace
    /// paths the file tools list, narrowed by what is being typed after the
    /// `@` (`model_mention`).
    pub(crate) mention: Option<Mention>,
    /// The full `@` listing kept for the session, and whether a turn has changed
    /// files since it was walked (`model_mention`).
    pub(crate) mention_cache: Option<MentionCache>,
    pub(crate) mention_stale: bool,
    /// The last thing the surface said on its own — a refused key, a worker's
    /// word — until it expires or the next one replaces it. It lives on the
    /// tick ([`Toast`]): `02` §4 gives it four seconds, and a tick is the only
    /// clock the model has.
    pub(crate) toast: Option<Toast>,
    /// Whether the open card shows its whole body (`v`), and how far that body
    /// is scrolled. Both are the card's own reading of a press, and both reset
    /// with it: a new call opens folded, at its first row.
    pub(crate) card_full: bool,
    pub(crate) card_scroll: usize,
    /// The pane that owns the screen while it is open, if one does: it takes
    /// the keyboard before the card and the composer, and it is painted over
    /// the transcript (`02` §8).
    pub(crate) overlay: Option<Overlay>,
    /// The own commands and skills a `/name` line runs.
    pub(crate) invocables: super::invocables::Invocables,
    /// How far the key sheet is scrolled: its body is taller than a short
    /// terminal, so the sheet scrolls rather than hides a group.
    pub(crate) help_scroll: usize,
    /// The entry the block cursor holds (`02` §6), if it holds one. While it
    /// does, the keyboard is the cursor's: Esc leaves it, Enter expands the
    /// block and `←` folds it, `c` copies it and `i` shows its provenance.
    pub(crate) focus: Option<EntryPath>,
    /// Whether the focused entry shows its inspector line (`02` §6's `i`).
    pub(crate) inspector: bool,
    /// Whether the transcript shows every step's full command and the outcome
    /// it reported (`Ctrl+O`), or one compact line per step. The compact
    /// transcript is the default: the steps are visible without a key.
    pub(crate) detail: bool,
    /// The frame a running step's spinner is drawn from: one step per tick, so
    /// a step in flight reads as working rather than as a settled dot.
    pub(crate) spinner: usize,
    /// What the composer remembers of the last turn: the message Esc-Esc puts
    /// back, and the resend that replaces that turn (`model_edit`).
    pub(crate) edit: Edit,
    /// Whether the surface notifies the operator, and after how long: the
    /// configuration's answer, or the default when the launch stated none.
    pub(crate) notify: Option<Notify>,
}

impl Model {
    /// The conversation, oldest turn first.
    pub(crate) fn turns(&self) -> &[TurnView] {
        self.transcript.turns()
    }

    /// The composer's text, as typing left it.
    pub(crate) fn composer(&self) -> &str {
        &self.composer
    }

    /// The call waiting for an answer, if one does.
    pub(crate) fn card(&self) -> Option<&Question> {
        self.card.as_ref()
    }

    /// The last thing the surface said on its own, if it still says it.
    pub(crate) fn toast(&self) -> Option<&str> {
        self.toast.as_ref().map(Toast::text)
    }

    /// The last thing the surface said, with the ticks it has left.
    pub(crate) fn toast_value(&self) -> Option<&Toast> {
        self.toast.as_ref()
    }

    /// The mode in force, as the status line's chip names it.
    pub(crate) const fn mode(&self) -> PermissionMode {
        self.mode
    }

    /// Whether a turn is running.
    pub(crate) const fn is_busy(&self) -> bool {
        self.busy
    }

    /// The database the run is connected to, named as the status line and the
    /// composer name it.
    pub(crate) fn database_name(&self) -> Option<&str> {
        self.database.as_deref()
    }

    /// The model the session talks to now, when a command has restated it.
    pub(crate) fn model_name(&self) -> Option<&str> {
        self.model_name.as_deref()
    }

    /// States the session's own model and database: what the command that moved
    /// them restated, so the status row names the session rather than the
    /// launch from here on.
    pub(crate) fn restated(&mut self, model: String, database: Option<String>) {
        self.model_name = Some(model);
        self.database = database;
    }

    /// What the row's meter segment says: the last request's share of the
    /// window, and what the session has cost so far — each present only when
    /// the session was told.
    pub(crate) const fn meters(&self) -> Meters {
        self.meters
    }

    /// Takes what the settled turn reported: the meters the row shows from the
    /// next frame on. A turn that reported nothing leaves the last ones stated,
    /// because an unreported figure is not a measurement of zero.
    pub(crate) fn metered(&mut self, meters: Meters) {
        if meters.input_tokens.is_some()
            || meters.cost_micros.is_some()
            || meters.session_tokens.is_some()
            || meters.estimated_micros.is_some()
        {
            self.meters = meters;
        }
    }

    /// Whether the run is paused at a stop the operator can continue from.
    pub(crate) const fn is_paused(&self) -> bool {
        self.paused
    }

    /// Whether this surface is a read-only record of an older session.
    pub(crate) const fn is_read_only_record(&self) -> bool {
        self.read_only_record
    }

    /// Puts one typed character at the composer's end.
    pub(crate) fn push(&mut self, character: char) {
        self.composer.push(character);
    }

    /// Puts a pasted block at the composer's end, verbatim: a paste is text,
    /// never a key press.
    pub(crate) fn insert(&mut self, text: &str) {
        self.composer.push_str(text);
    }

    /// Removes the composer's last character, if it has one.
    pub(crate) fn backspace(&mut self) -> bool {
        self.composer.pop().is_some()
    }

    /// Takes the composer's text, leaving the composer empty.
    pub(crate) fn take_composer(&mut self) -> String {
        std::mem::take(&mut self.composer)
    }

    /// States the mode the run's next call reads.
    pub(crate) fn set_mode(&mut self, mode: PermissionMode) {
        self.mode = mode;
    }

    /// Says something in the surface's own voice, replacing the last thing it
    /// said and restarting its clock: the newer words get the whole four
    /// seconds (`02` §4).
    pub(crate) fn say(&mut self, message: impl Into<String>) {
        self.toast = Some(Toast::new(message));
    }

    /// One tick of the toast's clock. A toast spends `02` §4's four seconds of
    /// ticks and is then gone; with nothing said, the tick changes nothing.
    pub(crate) fn tick_toast(&mut self) {
        if let Some(toast) = &mut self.toast
            && !toast.tick()
        {
            self.toast = None;
        }
    }

    /// One tick of the surface's clock: the toast ages, and the spinner turns
    /// one frame, so a step in flight moves on a screen nothing else moves.
    pub(crate) fn tick(&mut self) {
        self.spinner = self.spinner.wrapping_add(1);
        self.tick_toast();
    }
}
