use std::path::Path;
use std::time::Duration;

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

use super::failed;
use crate::StoreError;

/// Raised only when an older SAYA could no longer count right: it then refuses
/// the file, and its limits see only what it spends itself. A table or a column
/// it can ignore does not raise it.
const VERSION: i64 = 1;
/// How long one statement waits for another process's write.
const BUSY: Duration = Duration::from_secs(2);
/// Tries of an open that meets another process creating the file.
const TRIES: u32 = 20;
const PAUSE: Duration = Duration::from_millis(50);

pub(super) async fn open(path: &Path) -> Result<SqlitePool, StoreError> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        // A deleted chat's id is overwritten, not only unlinked.
        .pragma("secure_delete", "ON")
        .busy_timeout(BUSY);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .acquire_timeout(BUSY)
        .connect_with(options)
        .await
        .map_err(|error| failed(&error))?;
    let mut tries = 0;
    loop {
        match migrate(&pool).await {
            Err(StoreError::Unavailable) if tries < TRIES => {
                tries += 1;
                tokio::time::sleep(PAUSE).await;
            }
            Err(error) => return Err(error),
            Ok(()) => return Ok(pool),
        }
    }
}

/// Creates the table in an empty file. The write lock is taken before the
/// version is read, so of two processes that open a new file one creates it.
async fn migrate(pool: &SqlitePool) -> Result<(), StoreError> {
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await
        .map_err(|error| failed(&error))?;
    match version {
        VERSION => return Ok(()),
        0 => {}
        _ => return Err(StoreError::VersionUnsupported),
    }
    sqlx::query("PRAGMA journal_mode = WAL")
        .fetch_optional(pool)
        .await
        .map_err(|error| failed(&error))?;
    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| failed(&error))?;
    for statement in [
        "CREATE TABLE IF NOT EXISTS spending(\
         day TEXT NOT NULL, chat TEXT NOT NULL, call TEXT NOT NULL, provider TEXT NOT NULL, \
         model TEXT NOT NULL, \
         basis TEXT NOT NULL CHECK(basis IN ('reported', 'own_price', 'list_price', 'local', 'unknown')), \
         calls INTEGER NOT NULL CHECK(calls > 0), \
         input_tokens INTEGER NOT NULL CHECK(input_tokens >= 0), \
         output_tokens INTEGER NOT NULL CHECK(output_tokens >= 0), \
         micros INTEGER CHECK((micros IS NULL) = (basis = 'unknown') AND (micros IS NULL OR micros >= 0)), \
         PRIMARY KEY(day, chat, call, provider, model, basis)) WITHOUT ROWID",
        "CREATE INDEX IF NOT EXISTS spending_chat ON spending(chat)",
        "CREATE TABLE IF NOT EXISTS spending_forgotten(mark TEXT PRIMARY KEY, at INTEGER NOT NULL)",
        "PRAGMA user_version = 1",
    ] {
        sqlx::query(statement)
            .execute(&mut *transaction)
            .await
            .map_err(|error| failed(&error))?;
    }
    transaction.commit().await.map_err(|error| failed(&error))
}
