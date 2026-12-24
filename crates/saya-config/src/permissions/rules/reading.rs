//! What the offer needs from the matcher's own reading of a command, so the
//! offer and the match cannot disagree about where one command ends.

use std::path::Path;

use super::cd::strip_leading_cd;
use super::scan::{Sep, scan, tokens};

/// A command as the matcher reads it, after the leading `cd` it strips.
pub(crate) struct Reading {
    /// The segments, in order, as written.
    pub(crate) segments: Vec<String>,
    /// `seps[i]` is what follows `segments[i]`.
    pub(crate) seps: Vec<Sep>,
    /// The directory a stripped leading `cd` named, if there was one.
    pub(crate) cd: Option<String>,
    /// An unbalanced quote.
    pub(crate) unbalanced: bool,
    /// An output redirect to anything but an fd duplication or the null device.
    pub(crate) unsafe_redirect: bool,
}

/// Reads `command` the way [`super::decide`] does.
pub(crate) fn read(command: &str, workspace: Option<&Path>) -> Reading {
    let mut scan = scan(command);
    let cd = strip_leading_cd(&mut scan, workspace).map(|(dir, _)| dir);
    Reading {
        cd,
        segments: scan.segments,
        seps: scan.seps,
        unbalanced: scan.unbalanced,
        unsafe_redirect: scan.unsafe_redirect,
    }
}

/// A segment's words with surrounding quotes removed, as a rule reads them.
pub(crate) fn words(segment: &str) -> Vec<String> {
    tokens(segment)
}
