//! The allow side of the matcher: whether every segment of a command is
//! covered by an allow rule, an output filter piped from a covered command, or
//! neither — in which case the command asks.

use std::path::Path;

use super::CommandRules;
use super::guards::{is_guarded, script_inside};
use super::plumbing::is_output_filter;
use super::scan::{Scan, Sep};

/// Whether every segment is covered. An empty segment (a trailing separator, a
/// backgrounded command) is covered by nothing, and nothing is filtered out:
/// dropping it would silently widen the command.
///
/// A segment is covered when an allow rule names it and it is not a guarded
/// form ([`is_guarded`]) and, for a relative-path program, it still resolves
/// inside the workspace; or when it is a pure output filter fed by a pipe.
pub(super) fn covers(
    rules: &CommandRules,
    scan: &Scan,
    raw: &[Vec<String>],
    workspace: Option<&Path>,
    cd: Option<&str>,
) -> bool {
    raw.iter().enumerate().all(|(index, segment)| {
        let piped = index > 0 && scan.seps.get(index - 1) == Some(&Sep::Pipe);
        if piped && is_output_filter(&scan.segments[index]) {
            return true;
        }
        !is_guarded(segment)
            && rules
                .allow
                .iter()
                .any(|rule| rule.matches(segment) && script_inside(&segment[0], workspace, cd))
    })
}
