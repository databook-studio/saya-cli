//! Without the `databases` feature the surface answers no database command:
//! each type of `direct_db.rs` has no value here, so the shared layers' arms
//! over them are unreachable by construction.

use super::direct::Read;
use super::direct_run::DirectDeps;
use super::model::Model;
use super::msg::Worker;
use super::ops::{Asked, OpsDeps};
use crate::slash::db::DbSlash;

/// No direct command exists in this build.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Direct {}

/// No database operation exists in this build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DbWork {}

pub(super) fn read(_model: &Model, command: DbSlash) -> Read {
    match command {}
}

pub(super) fn read_op(_deps: &OpsDeps, command: DbSlash) -> Asked {
    match command {}
}

pub(super) fn perform_work(_deps: &OpsDeps, work: DbWork) -> Asked {
    match work {}
}

pub(crate) fn perform(_deps: &DirectDeps, command: Direct) -> Worker {
    match command {}
}
