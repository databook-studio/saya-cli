//! What is installed and loadable for a session: the user's lock and, in a
//! workspace, the project's lock, each entry re-verified against the store.
//! Resolving is offline and read-only; nothing is fetched here.

use std::fs;
use std::path::{Path, PathBuf};

use super::lock::{Entry, Lock};
use super::store::Store;
use super::trust::Trust;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    User,
    Project,
}

/// Where Saya keeps what it installs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Roots {
    pub(crate) config_home: PathBuf,
    pub(crate) state_dir: PathBuf,
}

impl Roots {
    /// The real folders: the config home and the state directory.
    pub(crate) fn current() -> Self {
        let state_dir = crate::state_path::state_db_path()
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        Self {
            config_home: crate::config::sources::user_config_dir(),
            state_dir,
        }
    }

    pub(crate) fn user_lock(&self) -> PathBuf {
        self.config_home.join("packages.toml")
    }
}

pub(crate) fn project_lock(workspace: &Path) -> PathBuf {
    workspace.join(".saya").join("packages.toml")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installed {
    pub(crate) entry: Entry,
    pub(crate) scope: Scope,
    /// The verified folder in the store.
    pub(crate) dir: PathBuf,
}

/// A project lock entry waiting for the user's trust decision, with the
/// project it was found in: trust is given per project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pending {
    pub(crate) entry: Entry,
    pub(crate) project: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Resolved {
    pub(crate) installed: Vec<Installed>,
    /// Project entries awaiting the user's trust decision.
    pub(crate) pending: Vec<Pending>,
    pub(crate) notices: Vec<String>,
}

/// Resolves what loads. `operator` is whether a person can be asked: without
/// one, an untrusted project entry is skipped, never fetched or loaded.
pub(crate) fn resolve(roots: &Roots, workspace: Option<&Path>, operator: bool) -> Resolved {
    let store = Store::new(&roots.state_dir);
    let trust = Trust::new(&roots.state_dir);
    let mut out = Resolved::default();
    match Lock::read(&roots.user_lock()) {
        Ok(lock) => {
            for entry in lock.entries {
                admit(&store, entry, Scope::User, &mut out);
            }
        }
        Err(error) => out.notices.push(format!("packages: the user's {error}")),
    }
    let Some(workspace) = workspace else {
        return out;
    };
    if fs::symlink_metadata(workspace.join(".saya")).is_ok_and(|m| m.file_type().is_symlink()) {
        out.notices.push(
            "packages: .saya is a symbolic link, so the project's packages are not read".into(),
        );
        return out;
    }
    match Lock::read(&project_lock(workspace)) {
        Ok(lock) => {
            for entry in lock.entries {
                if trust.is_trusted(&entry, workspace) {
                    admit(&store, entry, Scope::Project, &mut out);
                } else if operator {
                    out.pending.push(Pending {
                        entry,
                        project: workspace.to_path_buf(),
                    });
                } else {
                    out.notices.push(format!(
                        "package {}: skipped, the project package is not trusted \
                         (open this folder in Saya to review it)",
                        entry.name
                    ));
                }
            }
        }
        Err(error) => out.notices.push(format!("packages: the project's {error}")),
    }
    out
}

fn admit(store: &Store, entry: Entry, scope: Scope, out: &mut Resolved) {
    match store.verify(&entry.digest) {
        Ok(dir) => out.installed.push(Installed { entry, scope, dir }),
        Err(error) => out
            .notices
            .push(format!("package {}: skipped, {error}", entry.name)),
    }
}
