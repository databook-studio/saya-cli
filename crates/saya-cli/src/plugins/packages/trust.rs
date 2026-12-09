//! Which project packages the user has trusted: `<state>/trusted-packages`, one
//! `<commit> <digest> <name> <project> <url>` line each. A lock a repository
//! ships can name a package; only a line here lets it load. The key is the
//! whole pin plus the package's name and the project (a hash of its canonical
//! path): a lock that moves to another commit, renames the package or turns up
//! in another project asks again.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::fsutil::write_atomic;
use super::lock::Entry;
use crate::plugins::skills::read_capped;

/// Most lines kept; past it, a new trust decision is refused.
const MAX_LINES: usize = 512;

pub(crate) struct Trust {
    path: PathBuf,
}

/// The project as the key names it: a hash of its canonical path, so a folder
/// reached by two spellings is one project and the path itself is not stored.
fn project_key(project: &Path) -> String {
    let canonical = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    digest.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn line(entry: &Entry, project: &Path) -> Result<String, String> {
    let fields = [&entry.commit, &entry.digest, &entry.name, &entry.url];
    if fields
        .iter()
        .any(|f| f.is_empty() || f.chars().any(|c| c.is_whitespace() || c.is_control()))
    {
        return Err("a field of the package pin is not plain text".into());
    }
    Ok(format!(
        "{} {} {} {} {}",
        entry.commit,
        entry.digest,
        entry.name,
        project_key(project),
        entry.url
    ))
}

impl Trust {
    pub(crate) fn new(state_dir: &Path) -> Self {
        Self {
            path: state_dir.join("trusted-packages"),
        }
    }

    /// The lines on file. A file that cannot be read within its cap trusts
    /// nothing.
    fn lines(&self) -> Result<Vec<String>, String> {
        let text = read_capped(&self.path)?.unwrap_or_default();
        Ok(text
            .lines()
            .map(str::trim)
            .filter(|l| l.split(' ').count() == 5)
            .map(str::to_owned)
            .collect())
    }

    pub(crate) fn is_trusted(&self, entry: &Entry, project: &Path) -> bool {
        let Ok(wanted) = line(entry, project) else {
            return false;
        };
        self.lines().is_ok_and(|lines| lines.contains(&wanted))
    }

    pub(crate) fn trust(&self, entry: &Entry, project: &Path) -> Result<(), String> {
        let wanted = line(entry, project)?;
        let mut lines = self.lines()?;
        if lines.contains(&wanted) {
            return Ok(());
        }
        if lines.len() >= MAX_LINES {
            return Err("too many trusted packages; forget some first".into());
        }
        lines.push(wanted);
        self.save(&lines)
    }

    pub(crate) fn forget(&self, entry: &Entry, project: &Path) -> Result<(), String> {
        let wanted = line(entry, project)?;
        let mut lines = self.lines()?;
        lines.retain(|have| *have != wanted);
        self.save(&lines)
    }

    fn save(&self, lines: &[String]) -> Result<(), String> {
        let mut text = lines.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        write_atomic(&self.path, text.as_bytes())
    }
}
