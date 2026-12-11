//! The state-layer answers to the database slash commands: the profile
//! commands change or read the session's own profiles, and the rest are
//! carried to the loops that run them.

use super::{SessionAction, SessionState};
use crate::slash::db::DbSlash;

pub(super) fn apply(
    state: &mut SessionState,
    command: DbSlash,
    available: &[String],
) -> SessionAction {
    match command {
        DbSlash::Connect(name) => {
            if !available.iter().any(|profile| profile == &name) {
                return SessionAction::Error(format!("Unknown configured profile: {name}"));
            }
            state.profile = Some(name.clone());
            SessionAction::Message(format!("Selected profile: {name}"))
        }
        DbSlash::Connections => SessionAction::Message(if available.is_empty() {
            "No configured connection profiles. Add one to .saya/connections.toml \
             (see `saya config init`) or pass --connections."
                .into()
        } else {
            format!("Profiles: {}", available.join(", "))
        }),
        DbSlash::Include(name) => {
            if !available.iter().any(|profile| profile == &name) {
                return SessionAction::Error(format!("Unknown configured profile: {name}"));
            }
            if !state.included_profiles.contains(&name) {
                state.included_profiles.push(name.clone());
            }
            SessionAction::Message(format!("Included profile: {name}"))
        }
        DbSlash::Exclude(name) => {
            state.included_profiles.retain(|item| item != &name);
            SessionAction::Message(format!("Excluded profile: {name}"))
        }
        DbSlash::Columns(_) => {
            SessionAction::Message("Column selection applies in the interactive TUI.".into())
        }
        other => SessionAction::Db(other),
    }
}
