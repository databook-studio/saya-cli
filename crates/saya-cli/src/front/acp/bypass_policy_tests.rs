//! What Bypass permissions leaves in force: a deny rule still refuses a
//! command, and the file privacy rule still keeps a private file from the
//! model. Each has a control arm showing the same call is otherwise allowed.

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

const OPT_IN: &str = "[permissions]\nallow_bypass_in_editors = true\n";

async fn bypass_session(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
    let set = client
        .call(
            "session/set_mode",
            json!({"sessionId": id, "modeId": "bypass"}),
        )
        .await;
    assert!(set["result"].is_object(), "bypass was reached: {set}");
    id
}

async fn go(client: &mut Client, id: &str) {
    let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
    client.call("session/prompt", params).await;
}

fn failed_tool_calls(client: &Client) -> usize {
    client
        .notes
        .iter()
        .map(|n| &n["params"]["update"])
        .filter(|u| u["sessionUpdate"] == "tool_call_update" && u["status"] == "failed")
        .count()
}

fn touch() -> Vec<Reply> {
    vec![
        Reply::Call {
            name: "shell",
            arguments: json!({"command": "touch marker"}),
        },
        Reply::Text("done"),
    ]
}

#[tokio::test]
async fn a_deny_rule_still_refuses_a_command_under_bypass() {
    let control = Rig::new("byp-deny-control", touch());
    control.write_config("config.toml", OPT_IN);
    let (_, (asked, _)) = run(control.settings("coding"), async |client| {
        let id = bypass_session(client, &control).await;
        go(client, &id).await;
        (client.asked.len(), failed_tool_calls(client))
    })
    .await;
    assert_eq!(asked, 0, "bypass asks nothing");
    assert!(
        control.folder.join("marker").exists(),
        "control: bypass runs the command"
    );

    let rig = Rig::new("byp-deny", touch());
    rig.write_config("config.toml", OPT_IN);
    let (_, (asked, failed)) = run(rig.settings_denying("coding", &["touch"]), async |client| {
        let id = bypass_session(client, &rig).await;
        go(client, &id).await;
        (client.asked.len(), failed_tool_calls(client))
    })
    .await;
    assert_eq!(asked, 0);
    assert_eq!(failed, 1, "the denied call fails");
    assert!(
        !rig.folder.join("marker").exists(),
        "the denied command never ran"
    );
}

fn read(path: &'static str) -> Vec<Reply> {
    vec![
        Reply::Call {
            name: "read",
            arguments: json!({"path": path}),
        },
        Reply::Text("done"),
    ]
}

/// The text of the provider's requests after the first: what the model was
/// shown of the file.
async fn shown_of(path: &'static str, body: &str) -> (String, usize) {
    let rig = Rig::new(
        &format!("byp-priv-{}", path.trim_start_matches('.')),
        read(path),
    );
    rig.write_config("config.toml", OPT_IN);
    std::fs::write(rig.folder.join(path), body).unwrap();
    let (_, shown) = run(rig.settings("coding"), async |client| {
        let id = bypass_session(client, &rig).await;
        go(client, &id).await;
        let bodies: Vec<Value> = rig.provider.bodies().iter().map(|b| json!(b)).collect();
        (
            bodies
                .iter()
                .skip(1)
                .map(Value::to_string)
                .collect::<String>(),
            failed_tool_calls(client),
        )
    })
    .await;
    shown
}

#[tokio::test]
async fn the_file_privacy_rule_still_applies_under_bypass() {
    let (open_file, failed) = shown_of("notes.txt", "plain-visible-marker").await;
    assert!(
        open_file.contains("plain-visible-marker"),
        "control: an ordinary file is read"
    );
    assert_eq!(failed, 0);
    let (private, failed) = shown_of(".env", "API_TOKEN=private-secret-marker").await;
    assert!(
        !private.contains("private-secret-marker"),
        "a private file never reaches the model"
    );
    assert_eq!(failed, 1, "the read is refused");
}
