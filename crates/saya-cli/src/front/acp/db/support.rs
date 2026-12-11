//! Fixtures the database extension tests share: a seeded SQLite file, settings
//! that let query rows reach the model (or not), and a session opened over the
//! connections a host provides.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::server::Settings;
use super::super::test_client::Client;

/// A label no other rig of this process shares: a rig's lease outlives its
/// session for a moment, so every test opens its own.
pub(super) fn fresh(label: &str) -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    format!(
        "{label}-{}",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}

/// A `users (id, name)` table of `rows` rows, the first two `ada` and `grace`.
pub(super) async fn seed_sqlite(path: &Path, rows: usize) {
    let seed = sqlx::SqlitePool::connect_with(
        sqlx::sqlite::SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true),
    )
    .await
    .expect("the fixture database creates");
    sqlx::query("CREATE TABLE users (id INTEGER, name TEXT, note TEXT)")
        .execute(&seed)
        .await
        .expect("the fixture table creates");
    for id in 0..rows {
        let name = match id {
            0 => "ada".to_owned(),
            1 => "grace".to_owned(),
            other => format!("user {other}"),
        };
        sqlx::query("INSERT INTO users VALUES (?, ?, NULL)")
            .bind(id as i64)
            .bind(name)
            .execute(&seed)
            .await
            .expect("the fixture row inserts");
    }
    seed.close().await;
}

/// How many rows `users` holds, read straight from the file.
pub(super) async fn count_users(path: &Path) -> i64 {
    let pool = sqlx::SqlitePool::connect_with(
        sqlx::sqlite::SqliteConnectOptions::new()
            .filename(path)
            .read_only(true),
    )
    .await
    .expect("the fixture database opens");
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .expect("the rows count");
    pool.close().await;
    count
}

/// The rig's settings, with query data sharing stated: `allow` lets rows reach
/// the model, the way a user who turned `allow_data_sharing` on has it.
pub(super) fn settings(rig: &Rig, allow: bool) -> Settings {
    let mut settings = rig.settings("coding");
    let inner = Arc::clone(&settings.runtime);
    settings.runtime = Arc::new(move |cwd| {
        let mut runtime = inner(cwd)?;
        runtime.resolved.ai.allow_data_sharing = allow;
        // A connection that cannot be reached gives up in seconds, not minutes.
        runtime.resolved.query_timeout_seconds = 2;
        Ok(runtime)
    });
    settings
}

/// `initialize` as a host that states `capabilities`, then `session/new` with
/// `connections` in `_meta.saya.connections` when there are any.
pub(super) async fn open(
    client: &mut Client,
    rig: &Rig,
    capabilities: Value,
    connections: Option<Value>,
) -> Value {
    client.initialize_with(capabilities).await;
    let mut params = json!({"cwd": rig.folder, "mcpServers": []});
    if let Some(connections) = connections {
        params["_meta"] = json!({"saya": {"connections": connections}});
    }
    client.call("session/new", params).await
}

pub(super) fn session_id(opened: &Value) -> String {
    opened["result"]["sessionId"]
        .as_str()
        .unwrap_or_else(|| panic!("no session: {opened}"))
        .to_owned()
}

pub(super) fn say(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

/// The `session/update` payloads among `notes`, in order.
pub(super) fn updates(notes: &[Value]) -> Vec<Value> {
    notes
        .iter()
        .filter(|note| note["method"] == "session/update")
        .map(|note| note["params"]["update"].clone())
        .collect()
}

/// A `docs (id, body)` table of `rows` rows whose bodies are `width` bytes.
pub(super) async fn seed_wide(path: &Path, rows: usize, width: usize) {
    let seed = sqlx::SqlitePool::connect_with(
        sqlx::sqlite::SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true),
    )
    .await
    .expect("the fixture database creates");
    sqlx::query("CREATE TABLE docs (id INTEGER, body TEXT)")
        .execute(&seed)
        .await
        .expect("the fixture table creates");
    for id in 0..rows {
        sqlx::query("INSERT INTO docs VALUES (?, ?)")
            .bind(id as i64)
            .bind("x".repeat(width))
            .execute(&seed)
            .await
            .expect("the fixture row inserts");
    }
    seed.close().await;
}

/// Every `_meta.saya.sql` payload among `notes`, in order.
pub(super) fn sql_events(notes: &[Value]) -> Vec<Value> {
    updates(notes)
        .into_iter()
        .filter_map(|update| update.pointer("/_meta/saya/sql").cloned())
        .collect()
}

/// `text` with every run of 16 or more hex digits (a digest of this run's paths)
/// replaced, so two runs over different folders compare.
fn mask_digests(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < bytes.len() {
        let run = bytes[at..]
            .iter()
            .take_while(|b| b.is_ascii_hexdigit())
            .count();
        if run >= 16 {
            out.push_str("<digest>");
            at += run;
        } else {
            out.push(char::from(bytes[at]));
            at += 1;
        }
    }
    out
}

/// Asserts two request bodies are the same text, digests of their own folders
/// aside; a difference is shown where it starts, not as two whole bodies.
pub(super) fn assert_same_text(left: &str, right: &str, why: &str) {
    let (left, right) = (mask_digests(left), mask_digests(right));
    if left == right {
        return;
    }
    let at = left
        .bytes()
        .zip(right.bytes())
        .position(|(a, b)| a != b)
        .unwrap_or(left.len().min(right.len()));
    let from = at.saturating_sub(120);
    let show = |text: &str| text.chars().skip(from).take(300).collect::<String>();
    panic!(
        "{why}: differ at byte {at}\n  left: {}\n right: {}",
        show(&left),
        show(&right)
    );
}
