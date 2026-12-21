//! The bounds and the privacy decisions of structured SQL events: rows and
//! bytes are cut and marked, the host's rows are the user's own data even when
//! the model's copy was cut or redacted, and the data-sharing gate holds.

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::sql_events_tests::{FLAG, query, ran, ran_over};
use super::support::{fresh, seed_sqlite, seed_wide, sql_events};

#[tokio::test]
async fn rows_past_the_cap_are_cut_and_marked() {
    let seen = ran(
        "sq-rows",
        FLAG(),
        true,
        60,
        "SELECT id FROM users ORDER BY id",
    )
    .await;
    let ok = sql_events(&seen.notes).pop().unwrap();
    assert_eq!(ok["status"], "ok");
    assert_eq!(ok["rowCount"], 50, "{}", ok["rowCount"]);
    assert_eq!(ok["rows"].as_array().unwrap().len(), 50);
    assert_eq!(ok["truncated"], true);
}

#[tokio::test]
async fn bytes_past_the_bound_are_cut_and_the_host_still_gets_what_the_model_did_not() {
    let rig = Rig::new(
        &fresh("sq-bytes"),
        query("SELECT id, body FROM docs ORDER BY id"),
    );
    let db = rig.root.join("studio.sqlite3");
    seed_wide(&db, 40, 10_000).await;
    let seen = ran_over(&rig, &db, FLAG(), true, "").await;
    let ok = sql_events(&seen.notes).pop().unwrap();
    let rows = ok["rows"].as_array().unwrap();
    assert!(!rows.is_empty() && rows.len() < 40, "{}", rows.len());
    assert!(Value::Array(rows.clone()).to_string().len() <= 262_144);
    assert_eq!(ok["truncated"], true);
    assert_eq!(ok["rowCount"], rows.len());
    // The model's own copy was cut far sooner: the host's view is its own.
    assert!(
        seen.bodies[1].contains("truncated"),
        "the model's result was cut"
    );
}

#[tokio::test]
async fn rows_the_model_sees_redacted_reach_the_host_raw() {
    let rig = Rig::new(&fresh("sq-raw"), query("SELECT note FROM users"));
    let db = rig.root.join("studio.sqlite3");
    seed_sqlite(&db, 1).await;
    let pool =
        sqlx::SqlitePool::connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&db))
            .await
            .unwrap();
    sqlx::query("UPDATE users SET note = 'password=hunter2-raw'")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    let seen = ran_over(&rig, &db, FLAG(), true, "").await;
    let ok = sql_events(&seen.notes).pop().unwrap();
    assert_eq!(
        ok["rows"],
        json!([["password=hunter2-raw"]]),
        "the user's own data, raw"
    );
    assert!(
        !seen.bodies[1].contains("hunter2-raw"),
        "the model's copy is redacted"
    );
}

#[tokio::test]
async fn with_data_sharing_off_the_gate_holds_and_no_rows_reach_anyone() {
    let seen = ran("sq-gate", FLAG(), false, 2, "SELECT name FROM users").await;
    for event in sql_events(&seen.notes) {
        assert_eq!(event["rows"], json!([]), "{event}");
        assert_ne!(event["status"], "ok", "{event}");
    }
    assert!(!seen.frames.contains("grace"), "no row left the database");
    assert!(!seen.bodies.iter().any(|b| b.contains("grace")));
}
