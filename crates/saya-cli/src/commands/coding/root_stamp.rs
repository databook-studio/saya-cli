//! A cheap, bounded fingerprint of what the working tree holds, so the root
//! can tell whether a shell call or a helper changed files. It reads Git's own
//! status (the same bounded read a job review uses for shell changes) and the
//! size and modification time of each listed path: no tree walk, no file
//! contents.

use super::NativeCodingJob;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

/// How long one status read may take. A wedged Git must not hold a tool call.
const STAMP_DEADLINE: Duration = Duration::from_secs(10);
/// The most listed paths whose size and time are read; the rest count only
/// toward the number of dirty paths.
const MAX_STAMPED_PATHS: usize = 1024;

impl NativeCodingJob {
    /// The fingerprint of `root`'s working-tree status, or `None` where it
    /// cannot be read (not a Git working tree, Git unavailable, a listing past
    /// its bound): then no change is claimed.
    pub(crate) async fn worktree_stamp(&self, root: &Path) -> Option<u64> {
        let entries = self
            .application
            .service
            .working_tree_status(root, &self.cancellation, STAMP_DEADLINE)
            .await
            .ok()?;
        let mut hasher = DefaultHasher::new();
        entries.len().hash(&mut hasher);
        for entry in entries.iter().take(MAX_STAMPED_PATHS) {
            if entry.path.starts_with(".saya") {
                continue;
            }
            entry.path.hash(&mut hasher);
            (entry.kind as u8).hash(&mut hasher);
            let (size, mtime_ns) = stat(root, &entry.path);
            (size, mtime_ns).hash(&mut hasher);
        }
        Some(hasher.finish())
    }
}

fn stat(root: &Path, path: &Path) -> (u64, u128) {
    let Ok(metadata) = std::fs::symlink_metadata(root.join(path)) else {
        return (0, 0);
    };
    let mtime_ns = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_nanos());
    (metadata.len(), mtime_ns)
}
