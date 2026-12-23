use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use saya_store::{MemoryFile, MemoryScope};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A temp directory of this test's own, holding `state.sqlite3` and the file.
pub(crate) struct Home(pub(crate) PathBuf);

impl Home {
    pub(crate) fn new(name: &str) -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("saya-memory-{name}-{}-{n}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub(crate) fn state_db(&self) -> PathBuf {
        self.0.join("state.sqlite3")
    }

    pub(crate) fn file(&self) -> MemoryFile {
        MemoryFile::beside(&self.state_db())
    }

    pub(crate) fn write(&self, content: &str) {
        std::fs::write(self.0.join("MEMORY.md"), content).unwrap();
    }

    pub(crate) fn read(&self) -> String {
        std::fs::read_to_string(self.0.join("MEMORY.md")).unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

#[cfg(unix)]
pub(crate) const ROOT: &str = "/work/shop";
#[cfg(windows)]
pub(crate) const ROOT: &str = r"C:\work\shop";

pub(crate) fn project() -> MemoryScope {
    MemoryScope::Project(ROOT.to_owned())
}

pub(crate) fn texts(file: &MemoryFile, scope: &MemoryScope) -> Vec<String> {
    file.items()
        .unwrap()
        .into_iter()
        .filter(|item| &item.scope == scope)
        .map(|item| item.text)
        .collect()
}
