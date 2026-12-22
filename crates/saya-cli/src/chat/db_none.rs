//! Without the `databases` feature no database command exists, so there is no
//! database operation to map.

use super::ops::Op;
use crate::slash::db::DbSlash;

/// No SQL query runs in this build, so there is no event to receive.
#[derive(Clone)]
pub(crate) enum SqlEvents {}

/// No context change belongs to a database in this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DbChange {}

pub(super) fn operation(command: &DbSlash) -> Op {
    match *command {}
}
