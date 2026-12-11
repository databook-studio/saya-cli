//! Without the `databases` feature there is no database slash command to apply.

use super::{SessionAction, SessionState};
use crate::slash::db::DbSlash;

pub(super) fn apply(
    _state: &mut SessionState,
    command: DbSlash,
    _available: &[String],
) -> SessionAction {
    match command {}
}
