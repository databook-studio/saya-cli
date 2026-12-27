//! What model calls cost, by day, chat, model and kind of call.
//!
//! One small file of its own beside the state store: the state store's version
//! is one an older SAYA refuses to open, and two versions may share a folder.
//! A row holds counts and names only, never a word of a chat, a path or a key.
//! Rows add up in place, so every process that spends counts into the same day
//! and a sum reads few rows.

mod day;
mod forget;
mod rows;
mod schema;

use std::path::Path;

use sqlx::SqlitePool;

use crate::{StoreError, sqlite_support};

pub use day::SpendingDay;
pub use rows::{SpendingBasis, SpendingEntry, SpendingSum, SpendingTotals, UnpricedModel};

/// The recorded days that are kept, newest first. Counted by recorded day and
/// not by age, so a clock that jumps ahead once cannot empty the record.
pub const MAX_SPENDING_DAYS: u32 = 400;
/// The rows that are kept. The month being counted is kept whatever its size.
pub const MAX_SPENDING_ROWS: u32 = 200_000;
/// The most one recorded amount may be, in micro-USD: sums stay exact.
pub(crate) const MAX_MICROS: u64 = 1_000_000_000_000_000;

/// The open spending record.
pub struct SpendingStore {
    pool: SqlitePool,
}

impl SpendingStore {
    /// Opens the record at `path`, creating it when there is none. A file a
    /// newer SAYA wrote is refused and left as it is.
    pub async fn open(path: &Path) -> Result<Self, StoreError> {
        sqlite_support::prepare_path(path)?;
        let pool = schema::open(path).await?;
        sqlite_support::secure_files(path)?;
        Ok(Self { pool })
    }

    /// Adds one call. The one statement is atomic across processes.
    pub async fn add(&self, entry: &SpendingEntry) -> Result<(), StoreError> {
        rows::add(&self.pool, entry).await
    }

    /// Has the record hold at least `entry`'s sums, of `calls` calls, in the row
    /// it belongs to. For a record that was made again: done twice, or on one
    /// that has them, it adds nothing.
    pub async fn at_least(&self, entry: &SpendingEntry, calls: u64) -> Result<(), StoreError> {
        rows::at_least(&self.pool, entry, calls).await
    }

    /// The ids that have cost nothing on `day` or the day before, at most
    /// `limit`: what they name may be gone.
    pub async fn idle(&self, day: &SpendingDay, limit: u32) -> Result<Vec<String>, StoreError> {
        forget::idle(&self.pool, day, limit).await
    }

    /// What `day`, its month and `chat` have cost.
    pub async fn totals(
        &self,
        day: &SpendingDay,
        chat: Option<&str>,
    ) -> Result<SpendingTotals, StoreError> {
        Ok(SpendingTotals {
            day: rows::sum_days(&self.pool, day.as_str(), day.as_str()).await?,
            month: rows::sum_days(&self.pool, &day.month_first(), &day.month_last()).await?,
            chat: match chat {
                Some(chat) => rows::sum_chat(&self.pool, chat).await?,
                None => SpendingSum::default(),
            },
        })
    }

    /// The models used in `day`'s month whose cost is not known, most used
    /// first, at most `limit`.
    pub async fn unpriced(
        &self,
        day: &SpendingDay,
        limit: u32,
    ) -> Result<Vec<UnpricedModel>, StoreError> {
        rows::unpriced(&self.pool, &day.month_first(), &day.month_last(), limit).await
    }

    /// Drops the oldest days beyond [`MAX_SPENDING_DAYS`] and
    /// [`MAX_SPENDING_ROWS`], never one of `day`'s month.
    pub async fn prune(&self, day: &SpendingDay) -> Result<(), StoreError> {
        forget::prune(&self.pool).await?;
        rows::prune(
            &self.pool,
            &day.month_first(),
            MAX_SPENDING_DAYS,
            MAX_SPENDING_ROWS,
        )
        .await
    }

    /// Takes the ids of deleted chats out of the record. What they cost stays
    /// in its day and month, added to the rows that name no chat, and a call of
    /// theirs that ends later is counted there too. Can be done again.
    pub async fn forget(&self, chats: &[String]) -> Result<(), StoreError> {
        forget::forget(&self.pool, chats).await
    }

    /// A chat of this id is open: its calls count into it, also when an
    /// earlier chat of the same name was deleted.
    pub async fn opened(&self, chat: &str) -> Result<(), StoreError> {
        forget::opened(&self.pool, chat).await
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }
}

/// A database failure: busy is worth another try, the rest is not.
fn failed(error: &sqlx::Error) -> StoreError {
    sqlite_support::map_open_error(error)
}

#[cfg(test)]
#[path = "spending/prune_tests.rs"]
mod prune_tests;
