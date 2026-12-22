//! Bypass permissions change who is asked, never what the database layer
//! allows: a write is still refused as read-only, and rows still stay from
//! the model unless the user's data-sharing choice lets them through.

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::test_client::run;
use super::sql_events_tests::{FLAG, query, studio};
use super::support::{
    count_users, fresh, open, say, seed_sqlite, session_id, settings, sql_events,
};

const OPT_IN: &str = "[permissions]\nallow_bypass_in_editors = true\n";

/// One scripted query in a session switched to bypass: the notes, how many
/// questions reached the editor, the provider's request bodies, whether the
/// switch was accepted, and the rows left in the table.
async fn under_bypass(
    label: &str,
    allow_sharing: bool,
    sql: &str,
) -> (Vec<Value>, usize, Vec<String>, bool, i64) {
    let rig = Rig::new(&fresh(label), query(sql));
    rig.write_config("config.toml", OPT_IN);
    let db = rig.root.join("studio.sqlite3");
    seed_sqlite(&db, 2).await;
    let (_, out) = run(settings(&rig, allow_sharing), async |client| {
        let id = session_id(&open(client, &rig, FLAG(), Some(studio(&db))).await);
        let set = client
            .call(
                "session/set_mode",
                json!({"sessionId": id, "modeId": "bypass"}),
            )
            .await;
        client
            .call("session/prompt", say(&id, "query the database"))
            .await;
        (
            client.notes.clone(),
            client.asked.len(),
            rig.provider.bodies(),
            set["result"].is_object(),
        )
    })
    .await;
    let rows = count_users(&db).await;
    (out.0, out.1, out.2, out.3, rows)
}

#[tokio::test]
async fn a_write_is_still_refused_as_read_only_under_bypass_and_nothing_changes() {
    for sql in [
        "DELETE FROM users",
        "DROP TABLE users",
        "UPDATE users SET name = 'x'",
    ] {
        let (notes, asked, _, switched, rows) = under_bypass("byp-sql-write", true, sql).await;
        assert!(switched, "bypass was reached for {sql}");
        let last = sql_events(&notes)
            .pop()
            .unwrap_or_else(|| panic!("no event for {sql}"));
        assert_eq!(last["status"], "refused", "{sql}: {last}");
        assert!(
            last["error"].as_str().unwrap().contains("read-only"),
            "{last}"
        );
        assert_eq!(asked, 0, "bypass asks nothing, the layer refuses");
        assert_eq!(rows, 2, "the table is untouched by {sql}");
    }
}

#[tokio::test]
async fn a_read_runs_unasked_under_bypass() {
    let (notes, asked, _, _, rows) = under_bypass(
        "byp-sql-read",
        true,
        "SELECT id, name FROM users ORDER BY id",
    )
    .await;
    let last = sql_events(&notes).pop().unwrap();
    assert_eq!(last["status"], "ok", "{last}");
    assert_eq!(asked, 0);
    assert_eq!(rows, 2);
}

#[tokio::test]
async fn the_data_sharing_choice_still_keeps_rows_from_the_model_under_bypass() {
    let sql = "SELECT id, name FROM users ORDER BY id";
    let (_, _, shared, _, _) = under_bypass("byp-share-on", true, sql).await;
    let (_, _, withheld, _, _) = under_bypass("byp-share-off", false, sql).await;
    let seen_by_model = |bodies: &[String]| bodies.iter().skip(1).any(|b| b.contains("grace"));
    assert!(
        seen_by_model(&shared),
        "control: rows reach the model when sharing is on"
    );
    assert!(
        !seen_by_model(&withheld),
        "rows stay from the model when sharing is off"
    );
}
