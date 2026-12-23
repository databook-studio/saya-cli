//! Approvals across the protocol: what is asked, what each answer does, and
//! what is never asked.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

async fn open(client: &mut Client, rig: &Rig) -> (String, Value) {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    let id = opened["result"]["sessionId"]
        .as_str()
        .unwrap_or_else(|| panic!("no session: {opened}"))
        .to_owned();
    (id, opened)
}

async fn prompt(client: &mut Client, id: &str) -> Value {
    let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
    client.call("session/prompt", params).await
}

fn update_kinds(client: &Client) -> Vec<(String, String)> {
    client
        .notes
        .iter()
        .map(|note| &note["params"]["update"])
        .filter(|u| {
            u["sessionUpdate"]
                .as_str()
                .is_some_and(|k| k.starts_with("tool_call"))
        })
        .map(|u| {
            (
                u["sessionUpdate"].as_str().unwrap().to_owned(),
                u["status"].as_str().unwrap_or("-").to_owned(),
            )
        })
        .collect()
}

fn write_script() -> Vec<Reply> {
    vec![
        Reply::Write {
            path: "out.txt",
            content: "hello",
        },
        Reply::Text("done"),
    ]
}

#[tokio::test]
async fn a_write_is_put_to_the_editor_and_runs_once_allowed() {
    let rig = Rig::new("perm-allow", write_script());
    let (_, (answer, asked, updates)) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let (id, _) = open(client, &rig).await;
        let answer = prompt(client, &id).await;
        (answer, client.asked.clone(), update_kinds(client))
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    assert_eq!(asked.len(), 1, "{asked:?}");
    let params = &asked[0]["params"];
    assert!(params["toolCall"]["toolCallId"].is_string());
    let options: Vec<&str> = params["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].as_str().unwrap())
        .collect();
    assert!(
        options.contains(&"allow_once") && options.contains(&"reject_once"),
        "{options:?}"
    );
    assert!(
        !params["options"].to_string().contains("always\""),
        "a saved project rule is never offered: {}",
        params["options"]
    );
    assert!(
        updates.contains(&("tool_call_update".into(), "in_progress".into())),
        "{updates:?}"
    );
    assert!(
        updates.contains(&("tool_call_update".into(), "completed".into())),
        "{updates:?}"
    );
    assert_eq!(
        std::fs::read_to_string(rig.folder.join("out.txt")).unwrap(),
        "hello"
    );
}

#[tokio::test]
async fn a_rejected_write_fails_and_changes_nothing() {
    let rig = Rig::new("perm-reject", write_script());
    let (_, (asked, updates)) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("reject_once"));
        let (id, _) = open(client, &rig).await;
        prompt(client, &id).await;
        (client.asked.len(), update_kinds(client))
    })
    .await;
    assert_eq!(asked, 1);
    assert!(
        updates.contains(&("tool_call_update".into(), "failed".into())),
        "{updates:?}"
    );
    assert!(!rig.folder.join("out.txt").exists());
}

#[tokio::test]
async fn an_answer_that_is_not_a_yes_is_a_no() {
    for (label, perm) in [
        ("cancelled", Perm::Cancelled),
        ("error", Perm::Error(-32601)),
        ("unknown", Perm::Select("surprise")),
    ] {
        let rig = Rig::new(&format!("perm-no-{label}"), write_script());
        let (_, ()) = run(rig.settings("coding"), async |client| {
            client.policy.push_back(perm.clone());
            let (id, _) = open(client, &rig).await;
            prompt(client, &id).await;
        })
        .await;
        assert!(!rig.folder.join("out.txt").exists(), "{label}");
    }
}

#[tokio::test]
async fn a_closed_transport_while_asking_is_a_no_and_the_server_exits_clean() {
    let rig = Rig::new("perm-closed", write_script());
    let (code, ()) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Hold);
        let (id, _) = open(client, &rig).await;
        let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
        client
            .send(json!({"jsonrpc":"2.0","id":50,"method":"session/prompt","params":params}))
            .await;
        while client.asked.is_empty() {
            let frame = client.frame().await.expect("the server is still there");
            if frame.get("method").is_some() && frame.get("id").is_some() {
                client.asked.push(frame);
            }
        }
    })
    .await;
    assert_eq!(code, 0);
    assert!(!rig.folder.join("out.txt").exists());
}

#[tokio::test]
async fn allow_for_the_session_is_offered_with_a_grant_and_stops_the_asking() {
    let rig = Rig::new(
        "perm-session",
        vec![
            Reply::Call {
                name: "shell",
                arguments: json!({"command": "mkdir -p one"}),
            },
            Reply::Call {
                name: "shell",
                arguments: json!({"command": "mkdir -p two"}),
            },
            Reply::Text("done"),
        ],
    );
    let (_, (asked, offered)) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_always"));
        let (id, _) = open(client, &rig).await;
        prompt(client, &id).await;
        let offered = client.asked[0]["params"]["options"].to_string();
        (client.asked.len(), offered)
    })
    .await;
    assert!(offered.contains("allow_always"), "{offered}");
    assert_eq!(asked, 1, "the second write ran under the session's grant");
    assert!(rig.folder.join("two").is_dir());
}

#[tokio::test]
async fn a_deny_listed_command_sends_no_permission_request() {
    let script = || {
        vec![
            Reply::Call {
                name: "shell",
                arguments: json!({"command": "touch marker"}),
            },
            Reply::Text("done"),
        ]
    };
    // The control: the same call without the rule is asked about.
    let control = Rig::new("perm-deny-control", script());
    let (_, asked) = run(control.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_always"));
        let (id, _) = open(client, &control).await;
        prompt(client, &id).await;
        client.asked.len()
    })
    .await;
    assert_eq!(
        asked, 1,
        "without a deny rule the command is put to the editor"
    );

    let rig = Rig::new("perm-deny", script());
    let (_, (asked, updates)) = run(rig.settings_denying("coding", &["touch"]), async |client| {
        client.policy.push_back(Perm::Select("allow_always"));
        let (id, _) = open(client, &rig).await;
        prompt(client, &id).await;
        (client.asked.len(), update_kinds(client))
    })
    .await;
    assert_eq!(asked, 0, "deny rules win before any ask");
    assert!(
        !rig.folder.join("marker").exists(),
        "the denied command never ran"
    );
    assert!(
        updates.contains(&("tool_call_update".into(), "failed".into())),
        "{updates:?}"
    );
}

#[tokio::test]
async fn modes_never_include_bypass_and_a_switch_takes_effect() {
    let rig = Rig::new("perm-modes", write_script());
    let (_, (modes, bypass, accepted, asked)) = run(rig.settings("coding"), async |client| {
        let (id, opened) = open(client, &rig).await;
        let modes = opened["result"]["modes"].clone();
        let bypass = client
            .call(
                "session/set_mode",
                json!({"sessionId": id, "modeId": "bypass"}),
            )
            .await;
        let accepted = client
            .call(
                "session/set_mode",
                json!({"sessionId": id, "modeId": "accept-edits"}),
            )
            .await;
        prompt(client, &id).await;
        (modes, bypass, accepted, client.asked.len())
    })
    .await;
    assert_eq!(modes["currentModeId"], "ask");
    let ids: Vec<&str> = modes["availableModes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["ask", "accept-edits", "read-only", "plan"]);
    assert_eq!(bypass["error"]["code"], -32602, "{bypass}");
    assert!(accepted["result"].is_object(), "{accepted}");
    assert_eq!(asked, 0, "accept-edits runs a workspace write unasked");
    assert!(rig.folder.join("out.txt").exists());
}

#[tokio::test]
async fn read_only_denies_a_write_without_asking() {
    let rig = Rig::new("perm-readonly", write_script());
    let (_, asked) = run(rig.settings("coding"), async |client| {
        let (id, _) = open(client, &rig).await;
        client
            .call(
                "session/set_mode",
                json!({"sessionId": id, "modeId": "read-only"}),
            )
            .await;
        prompt(client, &id).await;
        client.asked.len()
    })
    .await;
    assert_eq!(asked, 0);
    assert!(!rig.folder.join("out.txt").exists());
}

#[path = "bypass_tests.rs"]
mod bypass_tests;

#[path = "bypass_policy_tests.rs"]
mod bypass_policy_tests;

#[path = "setup_bypass_tests.rs"]
mod setup_bypass_tests;

#[path = "approval_tests.rs"]
mod approval_tests;

#[path = "person_reply_tests.rs"]
mod person_reply_tests;
