//! What installed packages hand to the two loaders: for each package, where its
//! commands and skills live in the store and how to name it. The loaders treat
//! them as a third source after the user's files and the project's.

use std::path::PathBuf;

use super::registry::{Installed, Resolved, Scope};

/// One package's folders, ready for the loaders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Provided {
    /// `<name>@<short commit>`, with ` (project)` for a project-scope package.
    pub(crate) origin: String,
    /// A project-scope package is repository text: untrusted, like a project
    /// skill.
    pub(crate) project: bool,
    pub(crate) commands_dir: PathBuf,
    pub(crate) skills_dir: PathBuf,
}

/// The verified packages for a session and what resolving them said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PackageSet {
    pub(crate) provided: Vec<Provided>,
    /// Packages skipped or refused: shown with the loaders' own diagnostics.
    pub(crate) notices: Vec<String>,
}

impl PackageSet {
    pub(crate) fn from_resolved(resolved: &Resolved) -> Self {
        Self {
            provided: resolved.installed.iter().map(provide).collect(),
            notices: resolved.notices.clone(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.provided.is_empty() && self.notices.is_empty()
    }

    /// The same set without its project-scope packages: what carries over when
    /// a session moves to another workspace.
    pub(crate) fn user_scope(&self) -> Self {
        Self {
            provided: self
                .provided
                .iter()
                .filter(|p| !p.project)
                .cloned()
                .collect(),
            notices: Vec::new(),
        }
    }
}

fn provide(installed: &Installed) -> Provided {
    let project = installed.scope == Scope::Project;
    let short: String = installed.entry.commit.chars().take(7).collect();
    let mut origin = format!("{}@{short}", installed.entry.name);
    if project {
        origin.push_str(" (project)");
    }
    Provided {
        origin,
        project,
        commands_dir: installed.dir.join("commands"),
        skills_dir: installed.dir.join("skills"),
    }
}
