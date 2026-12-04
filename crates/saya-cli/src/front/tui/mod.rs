//! The new TUI (`06` §5, units T0-T20).
//!
//! T0 landed the theme: semantic tokens, the glyph set and the `--ascii`
//! fallback as pure data, so the screens that follow name meaning instead of
//! hue. T3 lands the model, the messages it takes, the pure update that folds
//! them and the keymap that reads a press: one owner of state, and every
//! decision that leaves the surface a [`Cmd`] the runtime performs. T4 lands the
//! status line, the first pane: one pure function from the session's facts and a
//! width to the row a terminal paints. No terminal I/O, no widgets beyond the
//! line the pane builds itself, no drawing loop — the panes come later.
//!
//! T14 lands the runtime: the queue the producers fill (the input thread, the
//! session's front, the tick), the loop that folds every message waiting in it
//! through the pure update, the executor that performs the commands, and the
//! frame painted only when the model changed and at most thirty times a second
//! — the panes T4-T13 built, composed into one screen.
//!
//! T17 lands the background jobs drawer (`02` §8): `Ctrl+J` or bare `/job`
//! lists the run's jobs over the transcript, a job's call enters the session's
//! own card slot, and `x` asks before it cancels. The plumbing is today's
//! (`interactive::tui::coding`), re-exported rather than copied.

pub(crate) mod cards_keys;
pub(crate) mod changes_press;
pub(crate) mod direct;
pub(crate) mod direct_chart_args;
pub(crate) mod direct_export;
pub(crate) mod direct_run;
pub(crate) mod direct_save;
pub(crate) mod direct_trust;
pub(crate) mod focus;
mod focus_text;
pub(crate) mod history_keys;
pub(crate) mod jobs;
mod jobs_desk;
pub(crate) mod jobs_open;
pub(crate) mod keys;
pub(crate) mod live;
pub(crate) mod model;
pub(crate) mod model_card;
pub(crate) mod model_edit;
pub(crate) mod model_history;
pub(crate) mod model_mention;
pub(crate) mod model_overlay;
pub(crate) mod model_turn;
pub(crate) mod msg;
pub(crate) mod notify;
pub(crate) mod ops;
pub(crate) mod ops_deps;
pub(crate) mod ops_group;
pub(crate) mod ops_work;
pub(crate) mod ops_work_io;
pub(crate) mod overlay_keys;
pub(crate) mod overlay_press;
pub(crate) mod reload;
pub(crate) mod run;
pub(crate) mod run_clock;
pub(crate) mod run_cmd;
pub(crate) mod run_cmd_ops;
pub(crate) mod run_cmd_port;
pub(crate) mod run_draw;
pub(crate) mod run_draw_card;
pub(crate) mod run_draw_layout;
pub(crate) mod run_draw_overlay;
pub(crate) mod run_front;
mod run_front_meter;
pub(crate) mod run_handoff;
pub(crate) mod run_input;
pub(crate) mod run_launch;
pub(crate) mod run_panic;
pub(crate) mod run_screen;
pub(crate) mod sessions_keys;
pub(crate) mod sessions_picker;
pub(crate) mod setup;
pub(crate) mod theme;
pub(crate) mod update;
pub(crate) mod update_answer;
pub(crate) mod update_keys;
pub(crate) mod update_submit;
pub(crate) mod view;

// This `pub(crate)` surface is the surface's boundary: the runtime above it
// reads the model, feeds it messages and performs the commands it answers
// with. Nothing in the crate references it yet, so the re-exports read as
// unused in a lib build — they are the boundary, not dead code.
#[allow(unused_imports)]
pub(crate) use cards_keys::{CARD_PAGE_ROWS, CardIntent, card_intent};
#[allow(unused_imports)]
pub(crate) use direct::{Direct, DirectOutcome};
#[allow(unused_imports)]
pub(crate) use direct_run::DirectDeps;
#[allow(unused_imports)]
pub(crate) use direct_trust::{TrustStore, press as trust_press};
#[allow(unused_imports)]
pub(crate) use focus::EntryPath;
#[allow(unused_imports)]
pub(crate) use jobs::{JobReport, press as jobs_press};
#[allow(unused_imports)]
pub(crate) use jobs_desk::{JobDesk, NO_SUCH_JOB};
#[allow(unused_imports)]
pub(crate) use jobs_open::JobDeps;
#[allow(unused_imports)]
pub(crate) use keys::{CARD_HOLDS_MODE, Intent, intent};
#[allow(unused_imports)]
pub(crate) use live::LiveRuntime;
#[allow(unused_imports)]
pub(crate) use model::Model;
#[allow(unused_imports)]
pub(crate) use model_edit::Edit;
#[allow(unused_imports)]
pub(crate) use model_overlay::Overlay;
#[allow(unused_imports)]
pub(crate) use msg::{Cmd, Msg, Worker};
#[allow(unused_imports)]
pub(crate) use notify::Notify;
#[allow(unused_imports)]
pub(crate) use ops::{Asked, OpsDeps};
#[allow(unused_imports)]
pub(crate) use run::Runtime;
#[allow(unused_imports)]
pub(crate) use run_clock::{Clock, SystemClock};
#[allow(unused_imports)]
pub(crate) use run_cmd::{CmdPort, perform};
#[allow(unused_imports)]
pub(crate) use run_cmd_port::{PortParts, SessionPort};
#[allow(unused_imports)]
pub(crate) use run_draw::Facts;
#[allow(unused_imports)]
pub(crate) use run_draw_layout::Regions;
#[allow(unused_imports)]
pub(crate) use run_front::Forward;
#[allow(unused_imports)]
pub(crate) use run_input::{InputGate, spawn_input};
#[allow(unused_imports)]
pub(crate) use run_launch::{Surface, channel, run};
#[allow(unused_imports)]
pub(crate) use run_screen::{Screen, TtyScreen};
#[allow(unused_imports)]
pub(crate) use theme::{Charset, Glyph, Scheme, Token, bypass_chip, charset, form, glyph, style};
#[allow(unused_imports)]
pub(crate) use update::update;

#[cfg(test)]
#[path = "changes_fixture.rs"]
pub(crate) mod changes_fixture;

#[cfg(test)]
#[path = "run_draw_changes_tests.rs"]
mod run_draw_changes_tests;

#[cfg(test)]
#[path = "run_draw_changes_bounds_tests.rs"]
mod run_draw_changes_bounds_tests;

#[cfg(test)]
#[path = "update_changes_tests.rs"]
mod update_changes_tests;

#[cfg(test)]
#[path = "session_diff_tests.rs"]
mod session_diff_tests;

#[cfg(test)]
#[path = "cards_always_tests.rs"]
mod cards_always_tests;
#[cfg(test)]
#[path = "cards_keys_tests.rs"]
mod cards_keys_tests;

#[cfg(test)]
#[path = "a11y_fixture.rs"]
pub(crate) mod a11y_fixture;

#[cfg(test)]
#[path = "a11y_samples.rs"]
mod a11y_samples;

#[cfg(test)]
#[path = "a11y_tests.rs"]
mod a11y_tests;

#[cfg(test)]
#[path = "update_fixture.rs"]
mod update_fixture;

#[cfg(test)]
#[path = "update_tests.rs"]
mod update_tests;

// The `@` list: what typing a mention offers, and the keys that choose from it.
#[cfg(test)]
#[path = "mention_keys_tests.rs"]
mod mention_keys_tests;

#[cfg(test)]
#[path = "focus_fixture.rs"]
mod focus_fixture;

#[cfg(test)]
#[path = "focus_tests.rs"]
mod focus_tests;

#[cfg(test)]
#[path = "update_mode_tests.rs"]
mod update_mode_tests;

#[cfg(test)]
#[path = "update_palette_tests.rs"]
mod update_palette_tests;

#[cfg(test)]
#[path = "update_help_tests.rs"]
mod update_help_tests;

#[cfg(test)]
#[path = "update_card_pane_tests.rs"]
mod update_card_pane_tests;

#[cfg(test)]
#[path = "update_cycle_tests.rs"]
mod update_cycle_tests;

#[cfg(test)]
#[path = "update_seat_tests.rs"]
mod update_seat_tests;

#[cfg(test)]
#[path = "run_draw_seat_tests.rs"]
mod run_draw_seat_tests;

#[cfg(test)]
#[path = "history_echo_tests.rs"]
mod history_echo_tests;

#[cfg(test)]
#[path = "history_tests.rs"]
mod history_tests;

#[cfg(test)]
#[path = "reload_tests.rs"]
mod reload_tests;

#[cfg(test)]
#[path = "jobs_fixture.rs"]
mod jobs_fixture;

#[cfg(test)]
#[path = "jobs_tests.rs"]
mod jobs_tests;

#[cfg(test)]
#[path = "jobs_run_tests.rs"]
mod jobs_run_tests;

#[cfg(test)]
#[path = "jobs_desk_tests.rs"]
mod jobs_desk_tests;

#[cfg(test)]
#[path = "jobs_open_tests.rs"]
mod jobs_open_tests;

#[cfg(test)]
#[path = "jobs_unbound_tests.rs"]
mod jobs_unbound_tests;

#[cfg(test)]
#[path = "run_fixture.rs"]
pub(crate) mod run_fixture;

#[cfg(test)]
#[path = "run_fixture_port.rs"]
pub(crate) mod run_fixture_port;

#[cfg(test)]
#[path = "run_tests.rs"]
mod run_tests;

#[cfg(test)]
#[path = "run_mode_tests.rs"]
mod run_mode_tests;

#[cfg(test)]
#[path = "run_draw_calm_tests.rs"]
mod run_draw_calm_tests;

#[cfg(test)]
#[path = "run_draw_tests.rs"]
mod run_draw_tests;

#[cfg(test)]
#[path = "status_restate_tests.rs"]
mod status_restate_tests;

#[cfg(test)]
#[path = "run_draw_card_tests.rs"]
mod run_draw_card_tests;

#[cfg(test)]
#[path = "update_bell_tests.rs"]
mod update_bell_tests;

#[cfg(test)]
#[path = "update_edit_tests.rs"]
mod update_edit_tests;

#[cfg(test)]
#[path = "run_notify_tests.rs"]
mod run_notify_tests;

#[cfg(all(test, unix))]
#[path = "surface_rewind_tests.rs"]
mod surface_rewind_tests;

#[cfg(test)]
#[path = "run_input_tests.rs"]
mod run_input_tests;

#[cfg(test)]
#[path = "run_front_tests.rs"]
mod run_front_tests;

#[cfg(test)]
#[path = "direct_fixture.rs"]
mod direct_fixture;

#[cfg(test)]
#[path = "direct_paint_tests.rs"]
mod direct_paint_tests;

#[cfg(test)]
#[path = "direct_tests.rs"]
mod direct_tests;

#[cfg(test)]
#[path = "direct_trust_tests.rs"]
mod direct_trust_tests;

#[cfg(test)]
#[path = "direct_export_tests.rs"]
mod direct_export_tests;

// The `/setup` close the old surface rendered onto its app block by block: the
// meaning survives here, pinned against this surface's own landing.
#[cfg(test)]
#[path = "setup_tests.rs"]
mod setup_tests;

// The surface's command table, and the catalogue guard that says every command
// the palette offers is answered here.
#[cfg(test)]
#[path = "ops_fixture.rs"]
pub(crate) mod ops_fixture;

// The line the surface drives: the same session the line loop holds.
#[path = "line_surface.rs"]
pub(crate) mod line_surface;

// `/resume` on the same line: the record opened in place of the session's own.
pub(crate) mod line_resume;

#[cfg(test)]
#[path = "ops_tests.rs"]
mod ops_tests;

#[cfg(test)]
#[path = "ops_catalog_tests.rs"]
mod ops_catalog_tests;

// The surface's run, driven by a scripted provider: what a command does to the
// conversation the live run replays.
#[cfg(all(test, unix))]
#[path = "surface_fixture.rs"]
pub(crate) mod surface_fixture;

// The launch that builds one: the throwaway tree, the scripted endpoint and the
// port.
#[cfg(all(test, unix))]
#[path = "surface_fixture_launch.rs"]
pub(crate) mod surface_fixture_launch;

// Saves a record into the fixture's own store, lists what the picker offers,
// and resumes a record the way the picker's `↵` does. The fixture's callers
// reach it as `surface_fixture::surface`.
#[cfg(all(test, unix))]
#[path = "surface_fixture_resume.rs"]
pub(crate) mod surface_fixture_resume;

#[cfg(all(test, unix))]
#[path = "surface_tests.rs"]
mod surface_tests;

// The saved-session picker and `/resume` on the live run.
#[cfg(all(test, unix))]
#[path = "surface_resume_tests.rs"]
mod surface_resume_tests;

#[cfg(test)]
#[path = "update_sessions_tests.rs"]
mod update_sessions_tests;
