//! `session/delete`, and `session/list` past its first page.

use std::fs;

use saya_store::{FsSessionStore, RedactedSession, RunLink, SearchBounds};
use saya_types::JobId;
use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::job_records::owner;
use crate::commands::coding::parent_turn_provider::Reply;

const DELETE: &str = "session/delete";
const LIST: &str = "session/list";

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let answer = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    answer["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn prompt(session: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": "a marmalade question"}]})
}

fn ids(listed: &Value) -> Vec<String> {
    let rows = listed["result"]["sessions"].as_array().unwrap();
    rows.iter()
        .map(|row| row["sessionId"].as_str().unwrap().to_owned())
        .collect()
}

fn found(rig: &Rig) -> usize {
    let store = FsSessionStore::new(rig.settings("coding").session_dir);
    let bounds = SearchBounds {
        max_files: 100,
        max_bytes: 1 << 20,
        deadline: std::time::Instant::now() + std::time::Duration::from_secs(10),
    };
    let outcome = store.search("marmalade", 10, bounds, &|_| true, &|| false);
    outcome.unwrap().hits.len()
}

#[tokio::test]
async fn an_open_chat_is_deleted_and_nothing_finds_it() {
    let rig = Rig::new("delete-open", vec![Reply::Text("fine")]);
    let (_, (advertised, deleted, listed, again, prompted)) =
        run(rig.settings("coding"), async |client| {
            let first = client.initialize().await;
            let id = open(client, &rig).await;
            client.call("session/prompt", prompt(&id)).await;
            assert_eq!(found(&rig), 1);
            let deleted = client.call(DELETE, json!({"sessionId": id})).await;
            let listed = client.call(LIST, json!({})).await;
            let again = client.call(DELETE, json!({"sessionId": id})).await;
            let prompted = client.call("session/prompt", prompt(&id)).await;
            (first, deleted, listed, again, prompted)
        })
        .await;
    let capability = &advertised["result"]["agentCapabilities"]["sessionCapabilities"];
    assert_eq!(capability["delete"], json!({}), "{advertised}");
    assert_eq!(deleted["result"], json!({}), "{deleted}");
    assert!(ids(&listed).is_empty(), "{listed}");
    assert_eq!(again["result"], json!({}), "{again}");
    assert!(prompted["error"].is_object(), "{prompted}");
    assert_eq!(found(&rig), 0);
}

#[tokio::test]
async fn a_chat_with_a_turn_running_is_not_deleted() {
    let rig = Rig::new("delete-busy", vec![Reply::Text("late")]);
    rig.provider.hold_first();
    let (_, refused) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .send(json!({"jsonrpc":"2.0","id":70,"method":"session/prompt","params":prompt(&id)}))
            .await;
        while rig.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        client
            .send(json!({"jsonrpc":"2.0","id":71,"method":DELETE,
                         "params":{"sessionId": id, "_meta":{"saya":{"force": true}}}}))
            .await;
        let refused = client.answer().await;
        rig.provider.release();
        client.answer().await;
        refused
    })
    .await;
    assert_eq!(refused["id"], 71, "{refused}");
    assert_eq!(refused["error"]["data"]["reason"], "running", "{refused}");
}

/// A closed chat on disk, with a worker whose changes nobody applied.
fn saved_with_unapplied_worker(rig: &Rig) {
    let settings = rig.settings("coding");
    let job = |name: &str| JobId::parse(name).unwrap();
    let jobs = settings.state_root.unwrap();
    for name in ["job-chat", "job-writer"] {
        fs::create_dir_all(jobs.join(name)).unwrap();
        fs::write(
            jobs.join(name).join("outcome.json"),
            r#"{"state":"completed"}"#,
        )
        .unwrap();
        let request =
            format!(r#"{{"job_id":"{name}","task":"t","write_paths":[],"origin":"session"}}"#);
        fs::write(jobs.join(name).join("request.json"), request).unwrap();
    }
    owner::record_owner(&jobs, &job("job-writer"), &job("job-chat")).unwrap();
    owner::set_unapplied(&jobs, &job("job-writer"), true).unwrap();
    record(
        rig,
        "chat",
        Some(RunLink {
            job: job("job-chat"),
            epoch: 1,
        }),
    );
}

fn record(rig: &Rig, id: &str, run: Option<RunLink>) {
    let dir = rig.settings("coding").session_dir;
    fs::create_dir_all(&dir).unwrap();
    let record = RedactedSession {
        id: id.to_owned(),
        workspace_root: Some(rig.folder.display().to_string()),
        run,
        ..RedactedSession::default()
    };
    fs::write(
        dir.join(format!("{id}.json")),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
}

#[tokio::test]
async fn unapplied_changes_take_force() {
    let rig = Rig::new("delete-unapplied", vec![]);
    saved_with_unapplied_worker(&rig);
    let (_, (refused, listed, forced)) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let refused = client.call(DELETE, json!({"sessionId": "chat"})).await;
        let listed = client.call(LIST, json!({})).await;
        let force = json!({"sessionId": "chat", "_meta": {"saya": {"force": true}}});
        (refused, listed, client.call(DELETE, force).await)
    })
    .await;
    assert_eq!(
        refused["error"]["data"]["reason"], "unappliedChanges",
        "{refused}"
    );
    assert_eq!(ids(&listed), ["chat"], "{listed}");
    assert_eq!(forced["result"], json!({}), "{forced}");
}

#[tokio::test]
async fn an_id_that_is_a_path_is_refused() {
    let rig = Rig::new("delete-path", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        client
            .call(DELETE, json!({"sessionId": "../outside"}))
            .await
    })
    .await;
    assert_eq!(answer["error"]["code"], -32602, "{answer}");
}

#[tokio::test]
async fn listing_goes_past_the_first_page_without_repeating() {
    let rig = Rig::new("list-pages", vec![]);
    for at in 0..120 {
        record(&rig, &format!("chat-{at:03}"), None);
    }
    let (_, (first, second, third, bad)) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let first = client.call(LIST, json!({})).await;
        // A chat already listed changes, and a new one appears, between pages.
        record(&rig, &ids(&first)[0], None);
        record(&rig, "chat-new", None);
        let cursor = first["result"]["nextCursor"].clone();
        let second = client.call(LIST, json!({"cursor": cursor})).await;
        let cursor = second["result"]["nextCursor"].clone();
        let third = client.call(LIST, json!({"cursor": cursor})).await;
        let bad = client.call(LIST, json!({"cursor": "nonsense"})).await;
        (first, second, third, bad)
    })
    .await;
    let mut all = [ids(&first), ids(&second), ids(&third)].concat();
    assert_eq!((ids(&first).len(), ids(&second).len()), (50, 50));
    assert_eq!(all.len(), 120, "every chat there at the start, once");
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 120);
    assert_eq!(third["result"].get("nextCursor"), None, "{third}");
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
}
