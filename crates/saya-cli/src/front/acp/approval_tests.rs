//! What a permission request states: the person sees exactly what they
//! approve, whatever the client renders.

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::test_client::{Perm, run};
use super::{open, prompt};
use crate::commands::coding::parent_turn_provider::Reply;

/// Runs one scripted call, declining it, and returns the permission params.
async fn asked(label: &str, name: &'static str, arguments: Value) -> Value {
    let rig = Rig::new(
        label,
        vec![Reply::Call { name, arguments }, Reply::Text("done")],
    );
    let (_, asked) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("reject_once"));
        let (id, _) = open(client, &rig).await;
        prompt(client, &id).await;
        client.asked.clone()
    })
    .await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    asked[0]["params"]["toolCall"].clone()
}

fn text(call: &Value) -> &str {
    call["content"][0]["content"]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no text content: {call}"))
}

#[tokio::test]
async fn a_command_is_the_title_and_is_stated_whole() {
    let command = "mkdir -p one\nmkdir -p two";
    let call = asked("approve-command", "shell", json!({"command": command})).await;
    assert_eq!(call["title"], "mkdir -p one … (+1 more line)", "{call}");
    assert_eq!(call["kind"], "execute");
    assert_eq!(text(&call), format!("in: .\n$ {command}"));
    assert_eq!(call["rawInput"], json!({"command": command, "cwd": "."}));
}

#[tokio::test]
async fn a_long_command_says_its_title_is_cut() {
    let command = format!("mkdir -p {}", "a/".repeat(300));
    let call = asked("approve-long", "shell", json!({"command": command})).await;
    let title = call["title"].as_str().unwrap();
    assert!(title.ends_with("… (cut, full command below)"), "{title}");
    assert!(title.chars().count() <= 200, "{title}");
    assert!(text(&call).contains(&command), "{call}");
}

#[tokio::test]
async fn a_secret_in_a_command_is_redacted_everywhere() {
    let command = "mkdir -p x\nexport API_KEY=sk-live-0123456789abcdef";
    let call = asked("approve-secret", "shell", json!({"command": command})).await;
    let sent = call.to_string();
    assert!(!sent.contains("0123456789abcdef"), "{sent}");
    assert!(text(&call).contains("API_KEY=[redacted]"), "{call}");
}

#[tokio::test]
async fn a_write_names_its_file_and_carries_its_diff() {
    let call = asked(
        "approve-write",
        "write",
        json!({"path": "out.txt", "content": "hello"}),
    )
    .await;
    assert_eq!(call["title"], "Write out.txt", "{call}");
    assert_eq!(call["kind"], "edit");
    assert_eq!(
        call["content"],
        json!([{"type": "diff", "path": "out.txt", "oldText": null, "newText": "hello"}])
    );
}
