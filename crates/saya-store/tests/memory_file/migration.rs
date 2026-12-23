use saya_store::{MemoryScope, SqliteStateStore, move_project_preferences};
use saya_types::WorktreeId;

use super::support::{Home, ROOT, project, texts};

/// A row as the previous release stored it.
async fn seed(home: &Home, store: &SqliteStateStore, worktree: &WorktreeId, rows: &[&str]) {
    // Opening the store creates the table; the rows are written directly.
    let _ = move_project_preferences(store, worktree, &home.file(), &project()).await;
    let url = format!("sqlite://{}", home.state_db().display());
    let pool = sqlx::SqlitePool::connect(&url).await.unwrap();
    for (index, text) in rows.iter().enumerate() {
        let id = format!("pp-{index:032x}");
        let record = serde_json::json!({
            "version": 1, "id": id, "worktree": worktree.as_str(), "text": text,
            "source": "user_explicit",
            "created_unix_ms": 1000 + index as i64, "updated_unix_ms": 1000 + index as i64,
        });
        sqlx::query(
            "INSERT INTO project_preferences(id, worktree, text_bytes, record_json, \
             created_unix_ms, updated_unix_ms) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(worktree.as_str())
        .bind(text.len() as i64)
        .bind(record.to_string())
        .bind(1000 + index as i64)
        .bind(1000 + index as i64)
        .execute(&pool)
        .await
        .unwrap();
    }
    pool.close().await;
}

async fn rows(home: &Home) -> i64 {
    let url = format!("sqlite://{}", home.state_db().display());
    let pool = sqlx::SqlitePool::connect(&url).await.unwrap();
    let count = sqlx::query_scalar("SELECT COUNT(*) FROM project_preferences")
        .fetch_one(&pool)
        .await
        .unwrap();
    pool.close().await;
    count
}

#[tokio::test]
async fn old_rows_move_once_and_only_this_folders() {
    let home = Home::new("move");
    let store = SqliteStateStore::new(home.state_db());
    let here = WorktreeId::from_canonical_path(ROOT).unwrap();
    let other = WorktreeId::from_canonical_path("/elsewhere").unwrap();
    seed(&home, &store, &here, &["first", "two\nlines"]).await;
    let second = SqliteStateStore::new(home.state_db());
    let (file, again) = (home.file(), home.file());
    let scope = project();
    let (a, b) = tokio::join!(
        move_project_preferences(&store, &here, &file, &scope),
        move_project_preferences(&second, &here, &again, &scope),
    );
    assert_eq!(a.unwrap() + b.unwrap(), 2, "each row moved exactly once");
    assert_eq!(texts(&home.file(), &project()), ["first", "two lines"]);
    assert_eq!(rows(&home).await, 0);
    // A forgotten line does not come back.
    home.file().forget_all(&project()).unwrap();
    assert_eq!(
        move_project_preferences(&store, &here, &home.file(), &scope)
            .await
            .unwrap(),
        0
    );
    assert!(texts(&home.file(), &project()).is_empty());
    assert_eq!(
        move_project_preferences(&store, &other, &home.file(), &MemoryScope::Everywhere)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn a_file_that_cannot_be_written_keeps_the_rows() {
    let home = Home::new("keep");
    let store = SqliteStateStore::new(home.state_db());
    let here = WorktreeId::from_canonical_path(ROOT).unwrap();
    seed(&home, &store, &here, &["keep me"]).await;
    std::fs::write(home.0.join("MEMORY.md"), [0xff_u8]).unwrap();
    assert!(
        move_project_preferences(&store, &here, &home.file(), &project())
            .await
            .is_err()
    );
    assert_eq!(rows(&home).await, 1);
    assert_eq!(std::fs::read(home.0.join("MEMORY.md")).unwrap(), [0xff_u8]);
}
