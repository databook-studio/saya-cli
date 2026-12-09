//! Which project packages the user has trusted: `<state>/trusted-packages`, one
//! `<commit> <digest> <url>` line each. A lock a repository ships can name a
//! package; only a line here lets it load. The key is the pin, not the name, so
//! a lock that moves to another commit asks again.

use std::path::{Path, PathBuf};

use super::fsutil::write_atomic;
use super::lock::Entry;
use crate::plugins::skills::read_capped;

/// Most lines kept; past it, a new trust decision is refused.
const MAX_LINES: usize = 512;

pub(crate) struct Trust {
    path: PathBuf,
}

fn line(entry: &Entry) -> Result<String, String> {
    let fields = [&entry.commit, &entry.digest, &entry.url];
    if fields
        .iter()
        .any(|f| f.is_empty() || f.chars().any(|c| c.is_whitespace() || c.is_control()))
    {
        return Err("a field of the package pin is not plain text".into());
    }
    Ok(format!("{} {} {}", entry.commit, entry.digest, entry.url))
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
            .filter(|l| l.split(' ').count() == 3)
            .map(str::to_owned)
            .collect())
    }

    pub(crate) fn is_trusted(&self, entry: &Entry) -> bool {
        let Ok(wanted) = line(entry) else {
            return false;
        };
        self.lines().is_ok_and(|lines| lines.contains(&wanted))
    }

    pub(crate) fn trust(&self, entry: &Entry) -> Result<(), String> {
        let wanted = line(entry)?;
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

    pub(crate) fn forget(&self, entry: &Entry) -> Result<(), String> {
        let wanted = line(entry)?;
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
