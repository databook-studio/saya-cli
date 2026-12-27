use sqlx::{Row, SqlitePool};

use super::{MAX_MICROS, SpendingDay, failed};
use crate::StoreError;

/// What a recorded amount rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpendingBasis {
    /// The provider said what the call cost.
    Reported,
    /// Estimated from a price the user stated.
    OwnPrice,
    /// Estimated from a bundled list price.
    ListPrice,
    /// Answered on this computer, which costs nothing.
    Local,
    /// No price and no report: the cost is not known.
    Unknown,
}

impl SpendingBasis {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reported => "reported",
            Self::OwnPrice => "own_price",
            Self::ListPrice => "list_price",
            Self::Local => "local",
            Self::Unknown => "unknown",
        }
    }
}

/// One finished model call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpendingEntry {
    pub day: SpendingDay,
    /// The chat or job that spent it, by id; empty for a call of neither.
    pub chat: String,
    /// What the call was for (`main`, `title`, `helper`…).
    pub call: &'static str,
    pub provider: String,
    pub model: String,
    pub basis: SpendingBasis,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Micro-USD; read as nothing when the basis is [`SpendingBasis::Unknown`].
    pub micros: u64,
}

/// What one stretch of the record adds up to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpendingSum {
    pub calls: u64,
    /// Calls whose cost is not known: the amounts below leave them out.
    pub unknown_calls: u64,
    pub reported_micros: u64,
    pub estimated_micros: u64,
}

impl SpendingSum {
    /// The known cost, reported and estimated.
    pub fn micros(&self) -> u64 {
        self.reported_micros.saturating_add(self.estimated_micros)
    }

    /// Adds one amount of `basis`.
    pub fn count(&mut self, basis: SpendingBasis, calls: u64, micros: u64) {
        self.calls = self.calls.saturating_add(calls);
        match basis {
            SpendingBasis::Unknown => self.unknown_calls = self.unknown_calls.saturating_add(calls),
            SpendingBasis::Reported => {
                self.reported_micros = self.reported_micros.saturating_add(micros);
            }
            _ => self.estimated_micros = self.estimated_micros.saturating_add(micros),
        }
    }
}

/// The three sums a limit is compared with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpendingTotals {
    pub day: SpendingSum,
    pub month: SpendingSum,
    pub chat: SpendingSum,
}

/// A model that was used and whose cost is not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpricedModel {
    pub provider: String,
    pub model: String,
    pub calls: u64,
}

/// An amount as the column holds it; never negative and never near overflow.
fn stored(value: u64) -> i64 {
    value.min(MAX_MICROS) as i64
}

fn read(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

/// What happens to a row that is there already.
const ADDED: &str = "calls = calls + excluded.calls, \
                     input_tokens = MIN(input_tokens + excluded.input_tokens, ?10), \
                     output_tokens = MIN(output_tokens + excluded.output_tokens, ?10), \
                     micros = MIN(micros + excluded.micros, ?10)";
const AT_LEAST: &str = "calls = MAX(calls, excluded.calls), \
                        input_tokens = MIN(MAX(input_tokens, excluded.input_tokens), ?10), \
                        output_tokens = MIN(MAX(output_tokens, excluded.output_tokens), ?10), \
                        micros = MIN(MAX(micros, excluded.micros), ?10)";

/// Adds one call.
pub(super) async fn add(pool: &SqlitePool, entry: &SpendingEntry) -> Result<(), StoreError> {
    write(pool, entry, 1, ADDED).await
}

/// Has the row of `entry` hold at least its sums and `calls` calls.
pub(super) async fn at_least(
    pool: &SqlitePool,
    entry: &SpendingEntry,
    calls: u64,
) -> Result<(), StoreError> {
    write(pool, entry, calls, AT_LEAST).await
}

async fn write(
    pool: &SqlitePool,
    entry: &SpendingEntry,
    calls: u64,
    on_conflict: &str,
) -> Result<(), StoreError> {
    let micros = (entry.basis != SpendingBasis::Unknown).then(|| stored(entry.micros));
    sqlx::query(&format!(
        "INSERT INTO spending(day, chat, call, provider, model, basis, calls, input_tokens, \
         output_tokens, micros) VALUES(?1, \
         CASE WHEN EXISTS(SELECT 1 FROM spending_forgotten WHERE mark = ?11) THEN '' ELSE ?2 END, \
         ?3, ?4, ?5, ?6, ?12, ?7, ?8, ?9) \
         ON CONFLICT(day, chat, call, provider, model, basis) DO UPDATE SET {on_conflict}"
    ))
    .bind(entry.day.as_str())
    .bind(&entry.chat)
    .bind(entry.call)
    .bind(&entry.provider)
    .bind(&entry.model)
    .bind(entry.basis.as_str())
    .bind(stored(entry.input_tokens))
    .bind(stored(entry.output_tokens))
    .bind(micros)
    .bind(MAX_MICROS as i64)
    .bind(super::forget::mark(&entry.chat))
    .bind(stored(calls))
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|error| failed(&error))
}

/// `TOTAL` rather than `SUM`: it cannot fail on overflow, and is exact far
/// beyond any amount the columns hold in practice.
const SUMS: &str = "SELECT basis, CAST(TOTAL(calls) AS INTEGER) AS calls, \
                    CAST(TOTAL(micros) AS INTEGER) AS micros FROM spending";

fn summed(rows: &[sqlx::sqlite::SqliteRow]) -> Result<SpendingSum, StoreError> {
    let mut sum = SpendingSum::default();
    for row in rows {
        let column = |error: sqlx::Error| failed(&error);
        let basis: &str = row.try_get("basis").map_err(column)?;
        let calls = read(row.try_get("calls").map_err(column)?);
        let micros = read(row.try_get("micros").map_err(column)?);
        let basis = match basis {
            "reported" => SpendingBasis::Reported,
            "unknown" => SpendingBasis::Unknown,
            _ => SpendingBasis::ListPrice,
        };
        sum.count(basis, calls, micros);
    }
    Ok(sum)
}

pub(super) async fn sum_days(
    pool: &SqlitePool,
    first: &str,
    last: &str,
) -> Result<SpendingSum, StoreError> {
    let rows = sqlx::query(&format!(
        "{SUMS} WHERE day BETWEEN ?1 AND ?2 GROUP BY basis"
    ))
    .bind(first)
    .bind(last)
    .fetch_all(pool)
    .await
    .map_err(|error| failed(&error))?;
    summed(&rows)
}

pub(super) async fn sum_chat(pool: &SqlitePool, chat: &str) -> Result<SpendingSum, StoreError> {
    let rows = sqlx::query(&format!("{SUMS} WHERE chat = ?1 GROUP BY basis"))
        .bind(chat)
        .fetch_all(pool)
        .await
        .map_err(|error| failed(&error))?;
    summed(&rows)
}

pub(super) async fn unpriced(
    pool: &SqlitePool,
    first: &str,
    last: &str,
    limit: u32,
) -> Result<Vec<UnpricedModel>, StoreError> {
    let rows = sqlx::query(
        "SELECT provider, model, CAST(TOTAL(calls) AS INTEGER) AS used FROM spending \
         WHERE basis = 'unknown' AND day BETWEEN ?1 AND ?2 \
         GROUP BY provider, model ORDER BY used DESC, provider, model LIMIT ?3",
    )
    .bind(first)
    .bind(last)
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(|error| failed(&error))?;
    rows.iter()
        .map(|row| {
            let column = |error: sqlx::Error| failed(&error);
            Ok(UnpricedModel {
                provider: row.try_get("provider").map_err(column)?,
                model: row.try_get("model").map_err(column)?,
                calls: read(row.try_get("used").map_err(column)?),
            })
        })
        .collect()
}

pub(super) async fn prune(
    pool: &SqlitePool,
    month_first: &str,
    days: u32,
    rows: u32,
) -> Result<(), StoreError> {
    // The newest day of those that go, by each bound: the day after the last
    // one kept, and the day the row count is passed on, counted from the newest.
    sqlx::query(
        "DELETE FROM spending WHERE day < ?1 AND (\
         day <= (SELECT day FROM (SELECT DISTINCT day FROM spending) ORDER BY day DESC \
         LIMIT 1 OFFSET ?2) \
         OR day <= (SELECT day FROM spending ORDER BY day DESC LIMIT 1 OFFSET ?3))",
    )
    .bind(month_first)
    .bind(days)
    .bind(rows)
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|error| failed(&error))
}
