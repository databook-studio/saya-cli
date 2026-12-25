//! The release documentation is a set of executable claims. This suite
//! pins only what was chosen to pin, against the real binary and the real
//! tree:
//!
//! - every slash command the 0.4.2 docs sections document appears in the
//!   binary's `/help` output (a real `--turn-file` run, isolated roots);
//! - the instruction caps are asserted through `/context`'s real output,
//!   with the expected numbers built from the config constants;
//! - the 1 KiB preference text bound is asserted through behaviour (the
//!   64-item cap is already covered by `saya-types/tests/project_preference.rs`);
//!
//! No model and no TTY: every run is a slash command or a preferences
//! subcommand, and the provider env points at a dead address.

#[path = "support/saya_command.rs"]
mod saya_command;

#[path = "docs_claims/command_table.rs"]
mod command_table;
#[path = "docs_claims/context_limits.rs"]
mod context_limits;
#[path = "docs_claims/doc_commands.rs"]
mod doc_commands;
#[path = "docs_claims/help.rs"]
mod help;
#[path = "docs_claims/in_place.rs"]
mod in_place;
#[path = "docs_claims/limits_docs.rs"]
mod limits_docs;
#[path = "docs_claims/preferences.rs"]
mod preferences;
#[path = "docs_claims/quick_start.rs"]
mod quick_start;
#[path = "docs_claims/skills.rs"]
mod skills;
#[path = "docs_claims/support.rs"]
mod support;
