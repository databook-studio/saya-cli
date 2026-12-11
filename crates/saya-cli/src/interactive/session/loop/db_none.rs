//! Without the `databases` feature the loop intercepts no database command.

use super::{TurnContext, TurnOutcome};
use crate::slash::db::DbSlash;

pub(super) fn finish(
    command: DbSlash,
    _ctx: &mut TurnContext,
) -> Result<TurnOutcome, Box<dyn std::error::Error>> {
    match command {}
}
