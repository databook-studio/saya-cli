//! The new TUI's panes (`06` §5, units T4-T18): one function per region of the
//! frame, each a pure mapping from the facts the surface holds to the rows it
//! hands back, so a test can assert a whole region without a terminal.
//!
//! T4 lands the status line: one row that names the mode in force, what the
//! session can touch and what the surface is doing. What it may show and what
//! gives way when the terminal is narrow are two rules, so they are two files.
//!
//! T8 lands the composer (`02` §7): its state table and copy in `composer`, the
//! box it is drawn in in `composer_frame`.
//!
//! T9 lands the docked card: the call the operator has to answer, laid out as
//! the rows a pane paints — the caller's title, the call's facts verbatim, why
//! it is asked, the keys that answer it, and, for a clarification, the field
//! the answer is typed into.
//!
//! T5 lands the transcript: the conversation as the rows a terminal paints,
//! with the newest turn at the live edge. What one turn reads as is `turn`;
//! how the turns sit under each other is `transcript`.
//!
//! T10 lands the command palette (`02` §11): the catalogue rows a query fuzzy-matches
//! through their names and their aliases, the selected row's usage, and the box they
//! are painted in. The list is `slash/catalog`'s, read rather than copied.
//!
//! T7 lands the transcript's other blocks (`02` §3.4-§3.10): the turn's work —
//! an edit's diff in `blocks`, a command, a helper — and what ends it, in
//! `blocks_stop` (an error, a budget, a pause, a cancel) and `blocks_question`
//! (the model's question and the cue that answers it in the composer).
//!
//! T11 lands the two things the surface says about itself: the contextual help sheet
//! (`02` §11) — the keys valid in the state the operator is in, read from one table
//! `help_keys` holds — and the toast (`02` §4), whose four seconds are counted in the
//! runtime's ticks.
//!
//! T12 lands the sessions picker (`02` §10): the saved sessions an operator
//! chooses from, each row's state read from the resume decision the chat layer
//! already makes, a filter over the title and the database, and a delete that
//! asks before it acts.
//!
//! T13 lands the empty transcript (`02` §9): one screen per way a session can have
//! nothing to show yet, with the examples a connected database suggests read from
//! today's `starter_questions`.
//!
//! T18 lands the mode picker (`02` §8): the six modes of the one consent axis on
//! one screen, each with the one line it means, and the words a change says —
//! §3.10's transcript line and §4's toast.
//!
//! T17 lands the background jobs drawer (`02` §8): one row per job with its
//! state's mark and its facts, where a job's call enters the same card slot as
//! the session's, and where `x` asks before it cancels.

mod blocks;
mod blocks_notice;
mod blocks_question;
mod blocks_stop;
pub(crate) mod cards;
mod cards_body;
mod cards_choices;
mod cards_diff;
mod cards_family;
mod cards_place;
pub(crate) mod changes;
mod composer;
mod composer_frame;
mod empty;
mod empty_lines;
pub(crate) mod empty_suggestions;
mod empty_welcome;
mod help;
mod help_keys;
mod help_rows_a;
mod help_rows_b;
mod highlight;
mod highlight_keywords;
mod highlight_langs;
mod inspector;
pub(crate) mod jobs;
pub(crate) mod jobs_rows;
mod mention;
mod meters;
pub(crate) mod mode_picker;
pub(crate) mod mode_words;
pub(crate) mod package_trust;
mod palette;
mod palette_frame;
mod palette_match;
mod palette_rows;
pub(crate) mod pick;
mod pick_rows;
#[cfg(feature = "databases")]
mod result;
#[cfg(feature = "databases")]
mod result_table;
mod sessions;
mod sessions_cells;
mod sessions_row;
mod sessions_rows;
mod status;
mod status_fit;
mod status_segments;
mod toast;
mod transcript;
pub(crate) mod trust;
mod turn;
mod turn_activity;
mod turn_focus;
mod turn_output;
mod turn_rows;

mod exports;
#[allow(unused_imports)]
pub(crate) use exports::*;
#[cfg(test)]
mod blocks_fixture;
#[cfg(test)]
mod blocks_ground_tests;
#[cfg(test)]
mod blocks_stop_tests;
#[cfg(test)]
mod blocks_tests;
#[cfg(test)]
mod blocks_wrap_tests;
#[cfg(test)]
mod cards_checkout_tests;
#[cfg(test)]
mod cards_diff_small_tests;
#[cfg(test)]
mod cards_diff_tests;
#[cfg(test)]
pub(crate) mod cards_fixture;
#[cfg(test)]
mod cards_panel_tests;
#[cfg(test)]
mod cards_place_tests;
#[cfg(test)]
mod cards_tests;
#[cfg(test)]
mod composer_steer_draft_tests;
#[cfg(test)]
mod composer_tests;
#[cfg(test)]
mod empty_fixture;
#[cfg(test)]
mod empty_snapshots;
#[cfg(test)]
mod empty_tests;
#[cfg(test)]
mod help_coverage_tests;
#[cfg(test)]
mod help_fixture;
#[cfg(test)]
mod help_tests;
#[cfg(test)]
mod mode_picker_tests;
// The `@` list's pane: the rows it paints, their width and their ASCII form.
#[cfg(test)]
mod detail_hint_tests;
#[cfg(test)]
mod jobs_empty_tests;
#[cfg(test)]
pub(crate) mod jobs_fixture;
#[cfg(test)]
mod jobs_helper_tests;
#[cfg(test)]
mod jobs_rows_tests;
#[cfg(test)]
mod jobs_tests;
#[cfg(test)]
mod mention_tests;
#[cfg(test)]
mod notice_collapse_tests;
#[cfg(test)]
mod palette_fixture;
#[cfg(test)]
mod palette_match_tests;
#[cfg(test)]
mod palette_order_tests;
#[cfg(test)]
mod palette_tests;
#[cfg(test)]
mod pick_rows_tests;
#[cfg(test)]
mod pick_tests;
#[cfg(feature = "databases")]
#[cfg(test)]
mod result_fixture;
#[cfg(feature = "databases")]
#[cfg(test)]
mod result_tests;
#[cfg(feature = "databases")]
#[cfg(test)]
mod result_view_tests;
#[cfg(test)]
mod sessions_fixture;
#[cfg(test)]
mod sessions_pane_tests;
#[cfg(test)]
mod sessions_rows_tests;
#[cfg(test)]
mod sessions_tests;
#[cfg(test)]
mod status_background_tests;
#[cfg(test)]
mod status_fit_tests;
#[cfg(test)]
mod status_fixture;
#[cfg(test)]
mod status_meter_tests;
#[cfg(test)]
mod status_tests;
#[cfg(test)]
mod toast_tests;
#[cfg(test)]
mod transcript_bang_tests;
#[cfg(test)]
mod transcript_detail_tests;
#[cfg(test)]
mod transcript_fixture;
#[cfg(test)]
mod transcript_focus_tests;
#[cfg(test)]
mod transcript_output_tests;
#[cfg(test)]
mod transcript_rhythm_tests;
#[cfg(test)]
mod transcript_steps_fixture;
#[cfg(test)]
mod transcript_tests;
#[cfg(test)]
mod welcome_suggestions_tests;
