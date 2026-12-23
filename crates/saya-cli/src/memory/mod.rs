//! The choices a person asked Saya to remember, as every surface reaches them:
//! `MEMORY.md` beside the state database, "Everywhere" and one section per
//! project. Nothing here grants a permission, and no permission, sandbox or SQL
//! decision reads it.

use std::path::Path;

use saya_store::{
    MemoryError, MemoryFile, MemoryItem, MemoryScope, SqliteStateStore, move_project_preferences,
};
use saya_types::WorktreeId;

pub(crate) fn file(store: &SqliteStateStore) -> MemoryFile {
    MemoryFile::beside(store.database_path())
}

/// Runs `work` on the file away from the async thread: a change waits for the
/// file's lock, and every editor chat shares one thread.
pub(crate) async fn off_thread<T: Send + 'static>(
    store: &SqliteStateStore,
    work: impl FnOnce(MemoryFile) -> Result<T, MemoryError> + Send + 'static,
) -> Result<T, MemoryError> {
    let file = file(store);
    tokio::task::spawn_blocking(move || work(file))
        .await
        .unwrap_or(Err(MemoryError::Unwritable))
}

/// The section of the project rooted at `root`, an already canonical path.
pub(crate) fn project_scope(root: &Path) -> MemoryScope {
    MemoryScope::Project(root.to_string_lossy().into_owned())
}

/// Moves what an earlier release kept for `root` in the database into the file.
/// A failure leaves the rows where they are, to move another time.
pub(crate) async fn adopt(store: &SqliteStateStore, root: &Path) {
    let Ok(worktree) = WorktreeId::from_canonical_path(&root.to_string_lossy()) else {
        return;
    };
    let _ = move_project_preferences(store, &worktree, &file(store), &project_scope(root)).await;
}

/// The choices that apply under `root`: everywhere's, then the project's. A
/// file that cannot be read holds none.
pub(crate) async fn choices(store: &SqliteStateStore, root: Option<&Path>) -> Vec<MemoryItem> {
    if let Some(root) = root {
        adopt(store, root).await;
    }
    let items = off_thread(store, |file| file.items()).await;
    applying(items.unwrap_or_default(), root)
}

/// `items` narrowed to the ones that apply under `root`, everywhere's first.
pub(crate) fn applying(items: Vec<MemoryItem>, root: Option<&Path>) -> Vec<MemoryItem> {
    let project = root.map(project_scope);
    let (mut all, mine): (Vec<_>, Vec<_>) = items
        .into_iter()
        .filter(|item| {
            item.scope == MemoryScope::Everywhere || Some(&item.scope) == project.as_ref()
        })
        .partition(|item| item.scope == MemoryScope::Everywhere);
    all.extend(mine);
    all
}
