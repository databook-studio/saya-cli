//! The user's `[hooks]` as one session sees them, in `_saya/sessionDetails`:
//! the event, the tool it watches and the command, for a host's popover. Only
//! what the user configured is listed, so a session with none says nothing.
//! The table is user-layer only (a repository cannot state a hook), so every
//! entry's source is `user`.

use saya_config::{HookEvent, ResolvedHooks};
use serde_json::{Value, json};

use super::updates::one_line;

/// The most hooks one answer lists, and the characters of each command.
pub(super) const MAX_HOOKS: usize = 50;
pub(super) const MAX_COMMAND_CHARS: usize = 200;

/// The configured hooks in the table's own order, bounded; empty when none.
pub(super) fn listed(hooks: &ResolvedHooks) -> Vec<Value> {
    HookEvent::ALL
        .into_iter()
        .flat_map(|event| {
            hooks.for_event(event).iter().map(move |hook| {
                let line = one_line(&hook.command().command_line());
                let command: String = line.chars().take(MAX_COMMAND_CHARS).collect();
                let mut row =
                    json!({"event": event.as_str(), "command": command, "source": "user"});
                if let Some(matcher) = hook.matcher() {
                    row["matcher"] = json!(matcher);
                }
                row
            })
        })
        .take(MAX_HOOKS)
        .collect()
}
