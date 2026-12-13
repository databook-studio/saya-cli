//! `_saya/grants/list` and `_saya/grants/remove`: the session's and the
//! folder's saved "always allow" rules, and the one way a host withdraws one.

use saya_config::{SavedRule, SavedRulesStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

async fn list(client: &mut Client, id: &str) -> Value {
    let answer = client
        .call("_saya/grants/list", json!({"sessionId": id}))
        .await;
    answer["result"].clone()
}

/// The rig folder's saved-rules store, where the server reads it.
fn saved(rig: &Rig) -> SavedRulesStore {
    crate::always_allow::store_in(&rig.root, &rig.folder)
}

fn save(rig: &Rig, prefix: &str) {
    let rule = SavedRule {
        prefix: prefix.to_owned(),
        saved_at: "2026-12-04T10:00:00Z".to_owned(),
        session: "earlier".to_owned(),
    };
    assert_eq!(saved(rig).save(rule), Ok(true));
}

#[tokio::test]
async fn a_new_session_lists_nothing() {
    let rig = Rig::new("grants-none", vec![]);
    let (_, grants) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        list(client, &id).await
    })
    .await;
    assert_eq!(grants["grants"], json!([]), "{grants}");
}

#[tokio::test]
async fn the_folders_saved_rules_are_listed_with_their_provenance() {
    let rig = Rig::new("grants-folder", vec![]);
    save(&rig, "cargo test");
    let (_, grants) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        list(client, &id).await
    })
    .await;
    assert_eq!(
        grants["grants"],
        json!([{
            "id": "folder:cargo test",
            "scope": "folder",
            "rule": "cargo test",
            "savedAt": "2026-12-04T10:00:00Z",
            "savedInSession": "earlier",
        }]),
        "{grants}"
    );
}

#[tokio::test]
async fn a_session_grant_is_listed_and_withdrawing_it_asks_again() {
    let script = vec![
        Reply::Call {
            name: "shell",
            arguments: json!({"command": "mkdir -p one"}),
        },
        Reply::Text("done"),
        Reply::Call {
            name: "shell",
            arguments: json!({"command": "mkdir -p two"}),
        },
        Reply::Text("done again"),
    ];
    let rig = Rig::new("grants-session", script);
    let (_, (listed, removed, after, asked)) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_always"));
        let id = open(client, &rig).await;
        let say = |text: &str| json!({"sessionId": id, "prompt": [{"type": "text", "text": text}]});
        client.call("session/prompt", say("one")).await;
        let listed = list(client, &id).await;
        let grant = listed["grants"][0]["id"].clone();
        let removed = client
            .call("_saya/grants/remove", json!({"sessionId": id, "id": grant}))
            .await;
        let after = list(client, &id).await;
        client.policy.push_back(Perm::Select("reject_once"));
        client.call("session/prompt", say("two")).await;
        (listed, removed, after, client.asked.len())
    })
    .await;
    assert_eq!(listed["grants"].as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed["grants"][0]["scope"], "session");
    assert!(
        listed["grants"][0]["id"]
            .as_str()
            .unwrap()
            .starts_with("session:")
    );
    assert_eq!(
        removed["result"],
        json!({"removed": true, "effective": "now"})
    );
    assert_eq!(after["grants"], json!([]));
    assert_eq!(asked, 2, "the command was put to the editor again");
}

#[tokio::test]
async fn removing_a_folder_rule_deletes_it_from_the_store() {
    let rig = Rig::new("grants-remove-folder", vec![]);
    save(&rig, "cargo test");
    save(&rig, "git status");
    let (_, (removed, again, after)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let params = json!({"sessionId": id, "id": "folder:cargo test"});
        let removed = client.call("_saya/grants/remove", params.clone()).await;
        let again = client.call("_saya/grants/remove", params).await;
        (removed, again, list(client, &id).await)
    })
    .await;
    assert_eq!(
        removed["result"],
        json!({"removed": true, "effective": "next sessions"}),
        "{removed}"
    );
    assert_eq!(again["result"]["removed"], false, "{again}");
    let left: Vec<&str> = after["grants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|grant| grant["rule"].as_str().unwrap())
        .collect();
    assert_eq!(left, ["git status"]);
    assert_eq!(saved(&rig).load().rules.len(), 1);
}

#[tokio::test]
async fn bad_ids_and_sessions_are_refused() {
    let rig = Rig::new("grants-bad", vec![]);
    let (_, answers) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        vec![
            client
                .call("_saya/grants/remove", json!({"sessionId": id, "id": "x"}))
                .await,
            client
                .call("_saya/grants/remove", json!({"sessionId": id}))
                .await,
            client
                .call(
                    "_saya/grants/remove",
                    json!({"sessionId": id, "id": "folder:rm -rf /"}),
                )
                .await,
            client
                .call("_saya/grants/list", json!({"sessionId": "ghost"}))
                .await,
        ]
    })
    .await;
    assert_eq!(answers[0]["error"]["code"], -32602, "{}", answers[0]);
    assert_eq!(answers[1]["error"]["code"], -32602, "{}", answers[1]);
    assert_eq!(answers[2]["error"]["code"], -32602, "{}", answers[2]);
    assert_eq!(answers[3]["error"]["code"], -32002, "{}", answers[3]);
}

#[tokio::test]
async fn the_capability_is_advertised() {
    let (_, answer) = run(super::test_client::bare_settings(), async |client| {
        client.initialize().await
    })
    .await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["grants"];
    assert_eq!(caps["maxGrants"], 192, "{answer}");
}
