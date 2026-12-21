//! Each team tool answers through the same operation the `/job` verbs and the
//! editor protocol use.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::sync::Arc;

use serde_json::json;

use super::TeamTools;
use super::team_tools_fixture::{call, direct, hub, lead, worker};
use crate::agent::tools::child::tests_root_compose_fixture as fixture;

#[tokio::test]
async fn team_status_lists_each_worker_and_the_last_ten_messages() {
    let case = fixture::Fixture::new("team-status", &["tracked.txt"]).await;
    let team = hub(&case);
    worker(&team, "helper-1");
    team.note_step("helper-1", "read src/lib.rs");
    for number in 0..12 {
        team.send("lead", "helper-1", &format!("note {number}"))
            .unwrap();
    }
    let status = call(lead(&case).await, "team_status", json!({}))
        .await
        .unwrap();
    let first = &status["workers"][0];
    assert_eq!(first["id"], "helper-1");
    assert_eq!(first["label"], "task of helper-1");
    assert_eq!(first["profile"], "wone");
    assert_eq!(first["provider"], "openai_compatible");
    assert_eq!(first["model"], "worker-model");
    assert_eq!(first["type"], "explore");
    assert_eq!(first["status"], "running");
    assert_eq!(first["step"], "read src/lib.rs");
    assert!(first["elapsed_ms"].is_u64());
    let messages = status["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 10);
    assert_eq!(messages[0]["text"], "note 2");
    assert_eq!(messages[9]["text"], "note 11");
}

#[tokio::test]
async fn team_send_reaches_the_worker_and_a_refusal_is_a_sentence() {
    let case = fixture::Fixture::new("team-send", &["tracked.txt"]).await;
    let team = hub(&case);
    let mail = worker(&team, "helper-1");
    let sent = call(
        lead(&case).await,
        "team_send",
        json!({"to": "helper-1", "text": "use the v2 schema"}),
    )
    .await
    .unwrap();
    assert_eq!(sent["sent"], true);
    assert_eq!(
        mail.0.lock().unwrap().as_slice(),
        ["From lead: use the v2 schema"]
    );
    let refused = call(
        lead(&case).await,
        "team_send",
        json!({"to": "helper-9", "text": "hello"}),
    )
    .await
    .unwrap_err();
    assert!(refused.contains("no worker named helper-9"), "{refused}");
}

#[tokio::test]
async fn a_worker_sends_to_the_lead_and_to_a_peer() {
    let case = fixture::Fixture::new("team-peer", &["tracked.txt"]).await;
    let team = hub(&case);
    worker(&team, "helper-1");
    let peer = worker(&team, "helper-2");
    let link = crate::commands::coding::team::TeamLink {
        hub: Arc::clone(&team),
        me: "helper-1".into(),
    };
    let root = direct(&case, Some(TeamTools::worker(link.clone()))).await;
    call(
        root,
        "team_send",
        json!({"to": "helper-2", "text": "api is up"}),
    )
    .await
    .unwrap();
    assert_eq!(
        peer.0.lock().unwrap().as_slice(),
        ["From helper-1 (task of helper-1): api is up"]
    );
    let root = direct(&case, Some(TeamTools::worker(link))).await;
    call(root, "team_send", json!({"to": "lead", "text": "blocked"}))
        .await
        .unwrap();
    let messages = team.messages(10);
    assert_eq!(messages.len(), 2);
    assert_eq!(
        (messages[1].from.as_str(), messages[1].to.as_str()),
        ("helper-1", "lead")
    );
}
