//! Removing every row of one job, when the chat it belongs to is deleted.
//! The connection runs with `secure_delete`, so the freed pages are zeroed.

use saya_types::JobId;
use sqlx::Row as _;

use crate::{SqliteStateStore, StoreError};

/// Every table keyed by job, children before what they reference.
const TABLES: [&str; 14] = [
    "coding_completions",
    "coding_transport_observations",
    "coding_approval_requests",
    "coding_checkout_operations",
    "coding_checkout_plans",
    "coding_budget_reservations",
    "coding_token_policies",
    "coding_budget_policies",
    "coding_runtime_authority",
    "coding_cancel_requests",
    "coding_children",
    "coding_managed_checkouts",
    "coding_events",
    "coding_jobs",
];

impl SqliteStateStore {
    /// The ids of the checkouts `job` owns, whose folders go with it.
    pub async fn coding_job_checkouts(&self, job: &JobId) -> Result<Vec<String>, StoreError> {
        Ok(
            sqlx::query("SELECT checkout_id FROM coding_managed_checkouts WHERE job_id=?")
                .bind(job.as_str())
                .fetch_all(self.pool().await?)
                .await
                .map_err(|_| StoreError::Unavailable)?
                .iter()
                .filter_map(|row| row.try_get::<String, _>("checkout_id").ok())
                .collect(),
        )
    }

    /// Removes the rows of `job` in one transaction. A job with no rows is
    /// already erased.
    pub async fn erase_coding_job(&self, job: &JobId) -> Result<(), StoreError> {
        let unavailable = |_| StoreError::Unavailable;
        let pool = self.pool().await?;
        let mut tx = pool.begin().await.map_err(unavailable)?;
        for table in TABLES {
            // The names are the constants above; only the id is data.
            let statement = format!("DELETE FROM {table} WHERE job_id=?");
            sqlx::query(&statement)
                .bind(job.as_str())
                .execute(&mut *tx)
                .await
                .map_err(unavailable)?;
        }
        tx.commit().await.map_err(unavailable)?;
        // The write-ahead log still holds the old pages until it is folded in.
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(pool)
            .await;
        Ok(())
    }
}
