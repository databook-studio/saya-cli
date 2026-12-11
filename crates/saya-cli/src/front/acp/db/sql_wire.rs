//! A SQL event as the host reads it: `_meta.saya.sql` on a `tool_call_update`.
//!
//! The rows are the connector's own JSON, cut to [`max_rows`] rows and
//! [`MAX_BYTES`] bytes with `truncated` saying so. Values go through as the
//! connector decoded them (it already renders decimals, dates and bytes as
//! strings); an integer a JavaScript host cannot hold exactly is sent as a
//! string, and its column says `bigint`. The connector's result carries
//! column names only, so a column's `type` is the JSON kind of its values.

use serde_json::{Value, json};

use crate::agent::tools::{SqlEvent, SqlStatus};

/// The most serialized row bytes one event carries.
pub(super) const MAX_BYTES: usize = 256 * 1024;
/// The most bytes of SQL one event carries.
const MAX_SQL_BYTES: usize = 16 * 1024;
/// The largest integer a JSON number holds exactly in a JavaScript host.
const SAFE_INTEGER: u64 = (1 << 53) - 1;

/// The most rows one event carries: the cap the model's own copy is cut at,
/// which is also what the connector was asked for.
pub(super) fn max_rows() -> usize {
    crate::agent::db::state_tools::model_row_cap(usize::MAX)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Unknown,
    Boolean,
    Integer,
    Bigint,
    Number,
    Text,
    Json,
    Mixed,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Boolean => "boolean",
            Self::Integer => "integer",
            Self::Bigint => "bigint",
            Self::Number => "number",
            Self::Text => "string",
            Self::Json => "json",
            Self::Mixed => "mixed",
        }
    }

    fn of(value: &Value) -> Option<Self> {
        Some(match value {
            Value::Null => return None,
            Value::Bool(_) => Self::Boolean,
            Value::Number(n) if n.is_f64() => Self::Number,
            Value::Number(n) => match (n.as_i64(), n.as_u64()) {
                (Some(i), _) if i.unsigned_abs() > SAFE_INTEGER => Self::Bigint,
                (None, Some(u)) if u > SAFE_INTEGER => Self::Bigint,
                _ => Self::Integer,
            },
            Value::String(_) => Self::Text,
            Value::Array(_) | Value::Object(_) => Self::Json,
        })
    }

    fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unknown, kind) | (kind, Self::Unknown) => kind,
            (a, b) if a == b => a,
            (Self::Integer | Self::Number, Self::Integer | Self::Number) => Self::Number,
            // A column with one big integer sends all of its integers as text.
            (Self::Integer | Self::Bigint, Self::Integer | Self::Bigint) => Self::Bigint,
            _ => Self::Mixed,
        }
    }
}

/// `text` cut to `max` bytes at a character boundary, marked when it was cut.
fn cut(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}... [truncated]", &text[..end])
}

/// The rows and columns of an event's result, bounded.
fn table(event: &SqlEvent) -> (Vec<Value>, Vec<Value>, bool) {
    let Some(result) = &event.result else {
        return (Vec::new(), Vec::new(), false);
    };
    let mut truncated = result.truncated;
    let mut rows: Vec<&Value> = result.rows.iter().collect();
    if rows.len() > max_rows() {
        rows.truncate(max_rows());
        truncated = true;
    }
    let mut kinds = vec![Kind::Unknown; result.columns.len()];
    for row in &rows {
        for (kind, cell) in kinds.iter_mut().zip(row.as_array().into_iter().flatten()) {
            if let Some(found) = Kind::of(cell) {
                *kind = kind.join(found);
            }
        }
    }
    let mut kept = Vec::with_capacity(rows.len());
    let mut bytes = 0usize;
    for row in rows {
        let cells: Vec<Value> = row
            .as_array()
            .into_iter()
            .flatten()
            .zip(&kinds)
            .map(|(cell, kind)| match (kind, cell) {
                (Kind::Bigint, Value::Number(n)) => Value::String(n.to_string()),
                _ => cell.clone(),
            })
            .collect();
        let cells = Value::Array(cells);
        bytes += cells.to_string().len();
        if bytes > MAX_BYTES {
            truncated = true;
            break;
        }
        kept.push(cells);
    }
    let columns = result
        .columns
        .iter()
        .zip(&kinds)
        .map(|(name, kind)| json!({ "name": name, "type": kind.name() }))
        .collect();
    (columns, kept, truncated)
}

const fn status_name(status: SqlStatus) -> &'static str {
    match status {
        SqlStatus::Running => "running",
        SqlStatus::Ok => "ok",
        SqlStatus::Error => "error",
        SqlStatus::Refused => "refused",
        SqlStatus::Cancelled => "cancelled",
    }
}

/// The event as `_meta.saya.sql`. The SQL and the error are redacted like any
/// other text that leaves; the rows are the user's own data and are not.
pub(super) fn event(query_id: &str, event: &SqlEvent) -> Value {
    let (columns, rows, truncated) = table(event);
    let mut wire = json!({
        "queryId": query_id,
        "connection": event.connection,
        "sql": cut(&saya_types::redact(&event.sql), MAX_SQL_BYTES),
        "status": status_name(event.status),
        "columns": columns,
        "rowCount": rows.len(),
        "rows": rows,
        "truncated": truncated,
        "elapsedMs": event.elapsed_ms,
    });
    if let Some(error) = &event.error {
        wire["error"] = json!(super::super::updates::one_line(error));
    }
    wire
}
