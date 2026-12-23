//! Test-only module registrations for the TUI surface.

#[allow(unused_imports)]
use super::*;

#[cfg(feature = "databases")]
#[cfg(test)]
#[path = "a11y_tests.rs"]
mod a11y_tests;
#[cfg(test)]
#[path = "cards_always_tests.rs"]
mod cards_always_tests;
#[cfg(test)]
#[path = "cards_keys_tests.rs"]
mod cards_keys_tests;
#[cfg(test)]
#[path = "run_draw_changes_bounds_tests.rs"]
mod run_draw_changes_bounds_tests;
#[cfg(test)]
#[path = "run_draw_changes_tests.rs"]
mod run_draw_changes_tests;
#[cfg(test)]
#[path = "session_diff_tests.rs"]
mod session_diff_tests;
#[cfg(test)]
#[path = "update_changes_tests.rs"]
mod update_changes_tests;
#[cfg(test)]
#[path = "update_tests.rs"]
mod update_tests;
// The `@` list: what typing a mention offers, and the keys that choose from it.
#[cfg(feature = "databases")]
#[cfg(test)]
#[path = "direct_export_tests.rs"]
mod direct_export_tests;
#[cfg(feature = "databases")]
#[cfg(test)]
#[path = "direct_paint_tests.rs"]
mod direct_paint_tests;
#[cfg(feature = "databases")]
#[cfg(test)]
#[path = "direct_trust_tests.rs"]
mod direct_trust_tests;
#[cfg(test)]
#[path = "focus_tests.rs"]
mod focus_tests;
#[cfg(test)]
#[path = "history_echo_tests.rs"]
mod history_echo_tests;
#[cfg(test)]
#[path = "history_tests.rs"]
mod history_tests;
#[cfg(test)]
#[path = "jobs_desk_tests.rs"]
mod jobs_desk_tests;
#[cfg(test)]
#[path = "jobs_helpers_approval_tests.rs"]
mod jobs_helpers_approval_tests;
#[cfg(test)]
#[path = "jobs_helpers_typing_tests.rs"]
mod jobs_helpers_typing_tests;
#[path = "package_trust_tests.rs"]
mod package_trust_tests;

#[path = "jobs_helpers_forward_tests.rs"]
mod jobs_helpers_forward_tests;
#[path = "jobs_helpers_withdraw_tests.rs"]
mod jobs_helpers_withdraw_tests;

#[path = "jobs_helpers_tests.rs"]
mod jobs_helpers_tests;
#[cfg(test)]
#[path = "jobs_open_tests.rs"]
mod jobs_open_tests;
#[cfg(test)]
#[path = "jobs_run_tests.rs"]
mod jobs_run_tests;

#[path = "jobs_tests.rs"]
mod jobs_tests;
#[cfg(feature = "databases")]
#[cfg(test)]
#[path = "jobs_unbound_tests.rs"]
mod jobs_unbound_tests;
#[cfg(test)]
#[path = "mention_files_tests.rs"]
mod mention_files_tests;
#[cfg(test)]
#[path = "mention_keys_tests.rs"]
mod mention_keys_tests;
#[cfg(test)]
#[path = "reload_tests.rs"]
mod reload_tests;
#[cfg(test)]
#[path = "run_draw_calm_tests.rs"]
mod run_draw_calm_tests;
#[cfg(test)]
#[path = "run_draw_card_tests.rs"]
mod run_draw_card_tests;

#[path = "diff_ground_tests.rs"]
mod diff_ground_tests;

#[path = "border_tests.rs"]
mod border_tests;
#[cfg(test)]
#[path = "run_draw_header_tests.rs"]
mod run_draw_header_tests;
#[cfg(test)]
#[path = "run_draw_meter_tests.rs"]
mod run_draw_meter_tests;
#[cfg(test)]
#[path = "run_draw_seat_tests.rs"]
mod run_draw_seat_tests;
#[cfg(test)]
#[path = "run_draw_tests.rs"]
mod run_draw_tests;
#[cfg(test)]
#[path = "run_front_tests.rs"]
mod run_front_tests;
#[cfg(test)]
#[path = "run_input_tests.rs"]
mod run_input_tests;
#[cfg(test)]
#[path = "run_mode_tests.rs"]
mod run_mode_tests;
#[cfg(test)]
#[path = "run_notify_tests.rs"]
mod run_notify_tests;
#[cfg(test)]
#[path = "run_tests.rs"]
mod run_tests;
#[cfg(test)]
#[path = "status_restate_tests.rs"]
mod status_restate_tests;
#[cfg(all(test, unix))]
#[path = "surface_rewind_tests.rs"]
mod surface_rewind_tests;
#[cfg(test)]
#[path = "update_bang_tests.rs"]
mod update_bang_tests;
#[cfg(test)]
#[path = "update_bell_tests.rs"]
mod update_bell_tests;
#[cfg(test)]
#[path = "update_card_pane_tests.rs"]
mod update_card_pane_tests;
#[cfg(test)]
#[path = "update_cycle_tests.rs"]
mod update_cycle_tests;
#[cfg(test)]
#[path = "update_edit_tests.rs"]
mod update_edit_tests;
#[cfg(test)]
#[path = "update_help_tests.rs"]
mod update_help_tests;
#[cfg(test)]
#[path = "update_mode_tests.rs"]
mod update_mode_tests;
#[cfg(test)]
#[path = "update_palette_tests.rs"]
mod update_palette_tests;
#[cfg(test)]
#[path = "update_path_tests.rs"]
mod update_path_tests;
#[cfg(test)]
#[path = "update_seat_tests.rs"]
mod update_seat_tests;
#[cfg(test)]
#[path = "update_skill_tests.rs"]
mod update_skill_tests;
// The `/setup` close the old surface rendered onto its app block by block: the
// meaning survives here, pinned against this surface's own landing.
#[cfg(test)]
#[path = "ops_catalog_tests.rs"]
mod ops_catalog_tests;
#[cfg(test)]
#[path = "ops_init_tests.rs"]
mod ops_init_tests;
#[cfg(test)]
#[path = "ops_review_tests.rs"]
mod ops_review_tests;
#[cfg(test)]
#[path = "ops_tests.rs"]
mod ops_tests;
#[cfg(test)]
#[path = "setup_tests.rs"]
mod setup_tests;
#[cfg(all(test, unix))]
#[path = "surface_phase_tests.rs"]
mod surface_phase_tests;
#[cfg(all(test, unix))]
#[path = "surface_tests.rs"]
mod surface_tests;
// The saved-session picker and `/resume` on the live run.
#[cfg(test)]
#[path = "pick_open_tests.rs"]
mod pick_open_tests;
#[cfg(test)]
#[path = "run_draw_pick_tests.rs"]
mod run_draw_pick_tests;
#[cfg(all(test, unix))]
#[path = "surface_resume_tests.rs"]
mod surface_resume_tests;
#[cfg(feature = "databases")]
#[cfg(all(test, unix))]
#[path = "surface_saved_tests.rs"]
mod surface_saved_tests;
#[cfg(all(test, unix))]
#[path = "surface_steer_record_tests.rs"]
mod surface_steer_record_tests;
#[cfg(all(test, unix))]
#[path = "surface_steer_tests.rs"]
mod surface_steer_tests;
#[cfg(test)]
#[path = "update_pick_tests.rs"]
mod update_pick_tests;
#[cfg(test)]
#[path = "update_sessions_tests.rs"]
mod update_sessions_tests;
