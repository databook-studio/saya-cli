//! Taking a deleted chat's id out of the record while its amounts stay.

use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use super::{MAX_MICROS, SpendingDay, failed};
use crate::StoreError;

/// How long a deleted id is refused, in seconds: far longer than a request can
/// last, and then nothing is left of it.
const REFUSED_SECONDS: i64 = 2 * 24 * 60 * 60;

/// What stands for an id that may not return: no part of the id itself.
pub(super) fn mark(chat: &str) -> String {
    let digest = Sha256::digest(format!("saya-spending-forgotten\n{chat}"));
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_secs()).ok())
        .unwrap_or(0)
}

/// Marked and merged in one transaction, so a call written before it is merged
/// and one written after it meets the mark, whichever process writes it.
pub(super) async fn forget(pool: &SqlitePool, chats: &[String]) -> Result<(), StoreError> {
    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| failed(&error))?;
    for chat in chats.iter().filter(|chat| !chat.is_empty()) {
        sqlx::query("INSERT OR REPLACE INTO spending_forgotten(mark, at) VALUES(?1, ?2)")
            .bind(mark(chat))
            .bind(now())
            .execute(&mut *transaction)
            .await
            .map_err(|error| failed(&error))?;
        sqlx::query(
            "INSERT INTO spending(day, chat, call, provider, model, basis, calls, input_tokens, \
             output_tokens, micros) SELECT day, '', call, provider, model, basis, calls, \
             input_tokens, output_tokens, micros FROM spending WHERE chat = ?1 \
             ON CONFLICT(day, chat, call, provider, model, basis) DO UPDATE SET \
             calls = calls + excluded.calls, \
             input_tokens = MIN(input_tokens + excluded.input_tokens, ?2), \
             output_tokens = MIN(output_tokens + excluded.output_tokens, ?2), \
             micros = MIN(micros + excluded.micros, ?2)",
        )
        .bind(chat)
        .bind(MAX_MICROS as i64)
        .execute(&mut *transaction)
        .await
        .map_err(|error| failed(&error))?;
        sqlx::query("DELETE FROM spending WHERE chat = ?1")
            .bind(chat)
            .execute(&mut *transaction)
            .await
            .map_err(|error| failed(&error))?;
    }
    transaction.commit().await.map_err(|error| failed(&error))?;
    // The log still has the pages as they were. A reader at work leaves it for
    // the next checkpoint, so a busy one is not a failure.
    let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .fetch_optional(pool)
        .await;
    Ok(())
}

pub(super) async fn idle(
    pool: &SqlitePool,
    day: &SpendingDay,
    limit: u32,
) -> Result<Vec<String>, StoreError> {
    sqlx::query_scalar(
        "SELECT chat FROM spending WHERE chat <> '' GROUP BY chat \
         HAVING MAX(day) < DATE(?1, '-1 day') ORDER BY MAX(day) LIMIT ?2",
    )
    .bind(day.as_str())
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(|error| failed(&error))
}

pub(super) async fn opened(pool: &SqlitePool, chat: &str) -> Result<(), StoreError> {
    sqlx::query("DELETE FROM spending_forgotten WHERE mark = ?1")
        .bind(mark(chat))
        .execute(pool)
        .await
        .map(|_| ())
        .map_err(|error| failed(&error))
}

pub(super) async fn prune(pool: &SqlitePool) -> Result<(), StoreError> {
    let now = now();
    sqlx::query("DELETE FROM spending_forgotten WHERE at < ?1 OR at > ?2")
        .bind(now - REFUSED_SECONDS)
        .bind(now + REFUSED_SECONDS)
        .execute(pool)
        .await
        .map(|_| ())
        .map_err(|error| failed(&error))
}
