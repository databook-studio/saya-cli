//! A config home and a workspace in throwaway folders, and the skills written
//! into them.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::Skills;

pub(super) struct Folders {
    pub(super) config: tempfile::TempDir,
    pub(super) work: tempfile::TempDir,
}

impl Folders {
    pub(super) fn new() -> Self {
        Self {
            config: tempfile::tempdir().expect("a config home"),
            work: tempfile::tempdir().expect("a workspace"),
        }
    }

    /// Writes `<config home>/skills/<folder>/SKILL.md`.
    pub(super) fn user(&self, folder: &str, text: &str) -> PathBuf {
        write_skill(&self.config.path().join("skills"), folder, text)
    }

    /// Writes `<workspace>/.saya/skills/<folder>/SKILL.md`.
    pub(super) fn project(&self, folder: &str, text: &str) -> PathBuf {
        write_skill(&self.work.path().join(".saya").join("skills"), folder, text)
    }

    pub(super) fn load(&self) -> Skills {
        Skills::load(self.config.path(), Some(self.work.path()))
    }

    pub(super) fn loaded(&self) -> Arc<Skills> {
        Arc::new(self.load())
    }
}

fn write_skill(root: &Path, folder: &str, text: &str) -> PathBuf {
    let dir = root.join(folder);
    fs::create_dir_all(&dir).expect("a skill folder");
    fs::write(dir.join("SKILL.md"), text).expect("a SKILL.md");
    dir
}

/// A well-formed `SKILL.md`.
pub(super) fn text(name: &str, description: &str, body: &str) -> String {
    format!("---\nname: {name}\ndescription: {description}\n---\n{body}\n")
}
