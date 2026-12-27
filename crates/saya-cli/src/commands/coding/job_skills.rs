//! Skills on a job's root run: the one loader and plugin the chat uses, offered
//! to every run a job drives (`saya -p`, `saya start`, `saya run`, a job started
//! from the TUI, a resumed job).
//!
//! A job has no operator to ask, so a skill is exactly what it is in a session:
//! text the model loads on request, bounded and labelled, granting nothing. With
//! no skill the run supplies no plugin registry at all, so its requests carry no
//! byte of the feature. `saya ask` is not a job run and loads none: it says what
//! it was asked and nothing else, and two identical questions send identical
//! bytes.

use crate::documents::shelf::Shelf;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{CodingApplication, NativeCodingJob, TurnInputs};
use crate::plugins::packages::provided::PackageSet;
use crate::plugins::skills::Skills;

impl NativeCodingJob {
    /// The skills this job's run offers: the user's own under the config home,
    /// then the workspace's `.saya/skills/` when the run has a workspace.
    pub(crate) fn load_skills(&self) -> Arc<Skills> {
        self.load_skills_from(&crate::config::sources::user_config_dir())
    }

    /// The same over an explicit config home.
    pub(crate) fn load_skills_from(&self, config_home: &Path) -> Arc<Skills> {
        offered(&self.application, config_home).skills
    }
}

/// What a job's run over one application offers: its skills, and the package
/// set they and the user commands are read with.
pub(crate) struct Offered {
    pub(crate) skills: Arc<Skills>,
    pub(crate) packages: PackageSet,
    /// The workspace the project's own files are read from, when there is one.
    pub(crate) workspace: Option<PathBuf>,
}

pub(crate) fn offered(application: &CodingApplication, config_home: &Path) -> Offered {
    let workspace = application
        .has_workspace()
        .then(|| application.root_path().to_path_buf());
    // A job has no operator: an untrusted project package is skipped, with
    // one stderr line, never fetched or loaded.
    let packages = crate::plugins::packages::session::headless(config_home, workspace.as_deref());
    let skills = Arc::new(Skills::load_with(
        config_home,
        workspace.as_deref(),
        &packages,
    ));
    Offered {
        skills,
        packages,
        workspace,
    }
}

impl TurnInputs {
    /// The inputs of a job's root run: the conversation it begins with, the
    /// skills plugin when `skills` holds any, and the attachment plugin when the
    /// task brought `documents`.
    pub(crate) fn for_job(
        seed: Vec<crate::chat::SettledTurn>,
        skills: &Arc<Skills>,
        documents: &Arc<Shelf>,
    ) -> Self {
        Self {
            seed,
            plugins: crate::plugins::skills::job_plugins(skills, documents),
            ..Self::default()
        }
    }
}
