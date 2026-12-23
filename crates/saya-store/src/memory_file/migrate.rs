//! The one-time move of the preferences an earlier release kept in SQLite.
//!
//! A row names its folder only by a hash of the path, so a folder's rows move
//! the first time that folder's memory is needed. The database's write lock is
//! held across the file write: a second process finds no rows, and a failure
//! at any step leaves them where they were. Rows go only after the file is
//! safely written.

use saya_types::{ProjectPreference, WorktreeId};

use super::{MemoryError, MemoryFile, MemoryScope, edit, io};
use crate::SqliteStateStore;

/// Moves `worktree`'s rows into `file` under `section`; how many moved. A row
/// that does not decode stays in the database.
pub async fn move_project_preferences(
    store: &SqliteStateStore,
    worktree: &WorktreeId,
    file: &MemoryFile,
    section: &MemoryScope,
) -> Result<usize, MemoryError> {
    let failed = |_| MemoryError::Unwritable;
    let pool = store.pool().await.map_err(|_| MemoryError::Unwritable)?;
    let held: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM project_preferences WHERE worktree = ?")
            .bind(worktree.as_str())
            .fetch_one(pool)
            .await
            .map_err(failed)?;
    if held == 0 {
        return Ok(0);
    }
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(failed)?;
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, record_json FROM project_preferences WHERE worktree = ? \
         ORDER BY created_unix_ms, id",
    )
    .bind(worktree.as_str())
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    let mut ids = Vec::new();
    let mut texts = Vec::new();
    for (id, json) in rows {
        let Ok(record) = ProjectPreference::from_json_bytes(json.as_bytes()) else {
            continue;
        };
        if record.worktree == *worktree && record.id.as_str() == id {
            // One line each; a newline becomes a space.
            texts.push(record.text.replace('\n', " ").trim().to_owned());
            ids.push(id);
        }
    }
    let (path, section) = (file.path().to_path_buf(), section.clone());
    // The file's lock is waited for on a thread of its own.
    tokio::task::spawn_blocking(move || {
        io::change(&path, |document| {
            // Written whole, past the section bounds too: the person can see and
            // prune them, and nothing is dropped.
            for text in &texts {
                let held = document.lines.iter().any(|line| {
                    matches!(&line.kind, super::document::Kind::Item(scope, body)
                        if *scope == section && body == text)
                });
                if !held {
                    edit::append(document, &section, text);
                }
            }
            Ok(())
        })
    })
    .await
    .map_err(|_| MemoryError::Unwritable)??;
    for id in &ids {
        sqlx::query("DELETE FROM project_preferences WHERE id = ? AND worktree = ?")
            .bind(id)
            .bind(worktree.as_str())
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
    }
    tx.commit().await.map_err(failed)?;
    Ok(ids.len())
}
