//! The panes that own the screen while they are open, and the model's side of
//! them.
//!
//! One pane at a time: it takes the keyboard before the card and the composer
//! ([`super::overlay_keys`]), and it is painted over the transcript
//! ([`super::run_draw_overlay`]). `/mode`'s picker is the first
//! ([`Overlay::Mode`]); `02` §11's command palette and key sheet
//! ([`Overlay::Palette`], [`Overlay::Help`]) sit beside it.
//!
//! The pane's own state lives with the pane (`view::mode_picker`); what this
//! module holds is the model's half — which pane is open, how the keyboard walks
//! it, and what a change says.

use saya_agent::PermissionMode;

use super::model::Model;
use super::view::ModePicker;
use super::view::Palette;
use super::view::Picker;
use super::view::changes::Changes;
use super::view::mode_words;
use super::view::pick::PickPane;
use crate::plugins::packages::registry::Pending;

/// A pane that owns the screen and the keyboard until it closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Overlay {
    /// `/mode` with no argument: the six modes on one screen (`02` §8).
    Mode(ModePicker),
    /// The command palette (`02` §11): `Ctrl+K`, or `/` typed into an empty
    /// composer. Its query and its selection are the pane's own.
    Palette(Palette),
    /// The key sheet (`02` §11): `?` typed into an empty composer, or `/help`.
    /// It draws the state the model is in, so it holds nothing of its own.
    Help,
    /// The background jobs drawer (`02` §8): `Ctrl+J` or `/job`. Its rows and
    /// its selection live on the model, because they are the run's jobs and
    /// stay current while the drawer is closed.
    Jobs,
    /// The changes pane (UI5): the files the last turn that wrote changed, each
    /// with its diff (`Ctrl+D`). Its scroll is the pane's own.
    Changes(Changes),
    /// The startup workspace-trust question (`02` §9.4, T16): opened once when
    /// the session bound no workspace, answered `y`/`n`.
    Trust,
    /// A project lock names a package the user has not trusted (7.3): the card
    /// asks once, `y`/`n`, with the packages still to ask about behind it.
    PackageTrust { entry: Pending, rest: Vec<Pending> },
    /// The saved sessions (`/sessions`, bare `/resume`): the records this
    /// process can open, newest first, and the `↵` that resumes one.
    Sessions(Picker),
    /// `/model` or `/provider` typed bare: the choices, a filter over them, and
    /// the `↵` that applies the typed command.
    Pick(PickPane),
}

impl Model {
    /// The pane that owns the screen while it is open, if one does.
    pub(crate) fn overlay(&self) -> Option<&Overlay> {
        self.overlay.as_ref()
    }

    /// Whether a pane owns the screen and the keyboard.
    pub(crate) const fn overlay_open(&self) -> bool {
        self.overlay.is_some()
    }

    /// The mode picker, while it is the pane that is open.
    pub(crate) fn mode_picker(&self) -> Option<&ModePicker> {
        match self.overlay.as_ref()? {
            Overlay::Mode(picker) => Some(picker),
            _ => None,
        }
    }

    /// The mode picker, while it is the pane that is open, to be walked.
    pub(crate) fn mode_picker_mut(&mut self) -> Option<&mut ModePicker> {
        match self.overlay.as_mut()? {
            Overlay::Mode(picker) => Some(picker),
            _ => None,
        }
    }

    /// The command palette, while it is the pane that is open.
    pub(crate) fn palette(&self) -> Option<&Palette> {
        match self.overlay.as_ref()? {
            Overlay::Palette(palette) => Some(palette),
            _ => None,
        }
    }

    /// The command palette, while it is the pane that is open, to be walked.
    pub(crate) fn palette_mut(&mut self) -> Option<&mut Palette> {
        match self.overlay.as_mut()? {
            Overlay::Palette(palette) => Some(palette),
            _ => None,
        }
    }

    /// Whether the newest turn that wrote changed a file, so the changes pane
    /// (`Ctrl+D`) has something to open (UI5).
    pub(crate) fn has_changes(&self) -> bool {
        !crate::front::view::last_changed(self.turns()).is_empty()
    }

    /// The changes pane, while it is the pane that is open.
    pub(crate) fn changes(&self) -> Option<&Changes> {
        match self.overlay.as_ref()? {
            Overlay::Changes(changes) => Some(changes),
            _ => None,
        }
    }

    /// Opens the changes pane at its first row: what the last turn that wrote
    /// changed, read at paint time.
    pub(crate) fn open_changes(&mut self) {
        self.overlay = Some(Overlay::Changes(Changes::default()));
    }

    /// Opens the changes pane on the whole-session diff, at its first row.
    pub(crate) fn open_session_diff(&mut self, diff: crate::commands::recovery::SessionDiff) {
        self.overlay = Some(Overlay::Changes(Changes {
            session: Some(diff),
            ..Changes::default()
        }));
    }

    /// Walks the changes pane by `step` rows; a negative count moves it up. It
    /// never moves above the first row.
    pub(crate) fn scroll_changes(&mut self, step: isize) {
        let Some(Overlay::Changes(changes)) = self.overlay.as_mut() else {
            return;
        };
        changes.scroll = if step.is_negative() {
            changes.scroll.saturating_sub(step.unsigned_abs())
        } else {
            changes.scroll.saturating_add(step as usize)
        };
    }

    /// Opens `02` §11's command palette on an empty query: every command the
    /// catalogue lists is offered until the operator narrows it.
    pub(crate) fn open_palette(&mut self) {
        self.overlay = Some(Overlay::Palette(Palette {
            skills: self.invocables.skills.clone(),
            ..Palette::default()
        }));
    }

    /// States the own commands and skills a `/name` line runs.
    pub(crate) fn set_invocables(&mut self, invocables: super::invocables::Invocables) {
        self.invocables = invocables;
    }

    /// Opens `02` §11's key sheet: the whole keyboard, grouped, read at paint
    /// time rather than captured here. It opens at its first row.
    pub(crate) fn open_help(&mut self) {
        self.overlay = Some(Overlay::Help);
        self.help_scroll = 0;
    }

    /// How far the key sheet's body is scrolled.
    pub(crate) const fn help_scroll(&self) -> usize {
        self.help_scroll
    }

    /// Moves the key sheet's body by `rows`, a negative count moving it up. It
    /// never moves above its first row; the pane clamps the far end against the
    /// body it paints.
    pub(crate) fn scroll_help(&mut self, rows: isize) {
        let moved = self.help_scroll as isize + rows;
        self.help_scroll = moved.max(0) as usize;
    }

    /// Opens the workspace-trust question (`02` §9.4): the one decision a
    /// session that bound no workspace is asked, once, on its own screen.
    pub(crate) fn open_trust(&mut self) {
        self.overlay = Some(Overlay::Trust);
    }

    /// Opens the package trust card on the first of `entries`; the rest are
    /// asked in order as each is answered. Nothing opens for an empty list.
    pub(crate) fn open_package_trust(&mut self, mut entries: Vec<Pending>) {
        if entries.is_empty() {
            return;
        }
        let entry = entries.remove(0);
        self.overlay = Some(Overlay::PackageTrust {
            entry,
            rest: entries,
        });
    }

    /// Answers the open package card: closes it, opens the next pending one,
    /// and returns the entry that was asked about.
    pub(crate) fn answer_package_trust(&mut self) -> Option<Pending> {
        let Some(Overlay::PackageTrust { entry, rest }) = self.overlay.take() else {
            return None;
        };
        self.open_package_trust(rest);
        Some(entry)
    }

    /// Whether the trust question is the pane that is open.
    pub(crate) fn trust_open(&self) -> bool {
        matches!(self.overlay, Some(Overlay::Trust))
    }

    /// Opens `/mode`'s picker on the mode in force (`02` §8).
    pub(crate) fn open_mode_picker(&mut self) {
        self.overlay = Some(Overlay::Mode(ModePicker::on(self.mode)));
    }

    /// Opens the saved-session picker over `rows`: the store's listing, read
    /// where the command was performed, so the pane opens with what was there.
    pub(crate) fn open_sessions(&mut self, rows: Vec<super::view::SessionRow>) {
        self.overlay = Some(Overlay::Sessions(Picker::new(rows)));
    }

    /// The saved-session picker, while it is the pane that is open.
    pub(crate) fn sessions_picker(&self) -> Option<&Picker> {
        match self.overlay.as_ref()? {
            Overlay::Sessions(picker) => Some(picker),
            _ => None,
        }
    }

    /// The saved-session picker, while it is the pane that is open, to be walked.
    pub(crate) fn sessions_picker_mut(&mut self) -> Option<&mut Picker> {
        match self.overlay.as_mut()? {
            Overlay::Sessions(picker) => Some(picker),
            _ => None,
        }
    }

    /// Opens the model or provider picker over `list`.
    pub(crate) fn open_pick(&mut self, list: crate::chat::pick::PickList) {
        self.overlay = Some(Overlay::Pick(PickPane::new(list)));
    }

    /// The model or provider picker, while it is the pane that is open.
    pub(crate) fn pick_pane(&self) -> Option<&PickPane> {
        match self.overlay.as_ref()? {
            Overlay::Pick(pane) => Some(pane),
            _ => None,
        }
    }

    /// The model or provider picker, while it is the pane that is open, to be
    /// walked.
    pub(crate) fn pick_pane_mut(&mut self) -> Option<&mut PickPane> {
        match self.overlay.as_mut()? {
            Overlay::Pick(pane) => Some(pane),
            _ => None,
        }
    }

    /// Closes the open pane, whatever it was: the transcript is the screen
    /// again.
    pub(crate) fn close_overlay(&mut self) {
        self.overlay = None;
    }

    /// Says a mode change where it happened: the one-sentence toast of `02` §4,
    /// and — only once there is a conversation to say it in — one compact line
    /// in the transcript (`02` §3.10). On a screen with no turns the notice is
    /// not written, so the welcome screen a Shift+Tab arrived on survives it.
    pub(crate) fn note_mode(&mut self, mode: PermissionMode) {
        if !self.transcript.turns().is_empty() {
            let message = mode_words::line(mode);
            self.transcript
                .current()
                .push(crate::front::Entry::Notice(crate::front::Notice {
                    message,
                }));
        }
        self.say(mode_words::toast(mode));
    }
}
