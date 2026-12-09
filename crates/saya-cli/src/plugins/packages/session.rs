//! Packages for one session: resolved from the real folders, once, and handed
//! to both loaders as one [`PackageSet`].

use std::path::Path;

use super::provided::PackageSet;
use super::registry::Pending;
use super::registry::{Roots, resolve};

/// How many skipped-package lines a run with no operator writes to stderr.
const MAX_STDERR_LINES: usize = 3;

/// What a session loads, and what still awaits the user's trust.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Session {
    pub(crate) set: PackageSet,
    /// Untrusted project entries a person can be asked about.
    pub(crate) pending: Vec<Pending>,
}

/// Resolves over explicit folders.
pub(crate) fn session_over(roots: &Roots, workspace: Option<&Path>, operator: bool) -> Session {
    let resolved = resolve(roots, workspace, operator);
    Session {
        set: PackageSet::from_resolved(&resolved),
        pending: resolved.pending,
    }
}

/// Resolves over the real config home and state directory.
pub(crate) fn session(workspace: Option<&Path>, operator: bool) -> Session {
    session_over(&Roots::current(), workspace, operator)
}

/// A run with no operator (`-p`, jobs, ACP): an untrusted project entry is
/// skipped, and one line per skipped package says so on stderr.
pub(crate) fn headless(config_home: &Path, workspace: Option<&Path>) -> PackageSet {
    let mut roots = Roots::current();
    roots.config_home = config_home.to_path_buf();
    let session = session_over(&roots, workspace, false);
    for line in session.set.notices.iter().take(MAX_STDERR_LINES) {
        eprintln!("{line}");
    }
    session.set
}

/// The same set as [`headless`], without the stderr lines: for a second reader
/// of one run's packages.
pub(crate) fn quiet(config_home: &Path, workspace: Option<&Path>) -> PackageSet {
    let mut roots = Roots::current();
    roots.config_home = config_home.to_path_buf();
    session_over(&roots, workspace, false).set
}
