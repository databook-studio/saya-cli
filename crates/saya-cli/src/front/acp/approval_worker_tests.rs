//! A worker's own permission request states as much as the lead's does, and
//! never attaches to the lead's card.

use serde_json::{Value, json};

use super::super::super::test_client::{Perm, run};
use super::team_review_tests::{repository, writer_lead};
use super::{launch, open, say, team, until_status};
use crate::commands::coding::parent_turn_provider::Reply;

/// The permission the writing worker asks for its one scripted call, and the
/// ids of the lead's own reported calls.
async fn worker_asked(label: &str, call: Reply) -> (Value, Vec<String>) {
    asked_from(label, call, writer_lead(), true).await
}

async fn asked_from(
    label: &str,
    call: Reply,
    lead: Vec<Reply>,
    wait: bool,
) -> (Value, Vec<String>) {
    let script = vec![call, Reply::Text("done\nOpen issues: none")];
    let t = team(label, lead, script);
    repository(&t.lead.folder);
    let (_, seen) = run(t.lead.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        if wait {
            until_status(client, "done").await;
        }
        let ask = client
            .asked
            .iter()
            .find(|ask| ask.pointer("/params/_meta/saya/worker").is_some())
            .unwrap_or_else(|| panic!("no worker request: {:?}", client.asked))["params"]
            ["toolCall"]
            .clone();
        let lead = client
            .notes
            .iter()
            .filter(|note| note["params"]["update"]["sessionUpdate"] == "tool_call")
            .filter_map(|note| note["params"]["update"]["toolCallId"].as_str())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        (ask, lead)
    })
    .await;
    seen
}

#[tokio::test]
async fn a_workers_write_is_an_edit_with_its_diff_on_its_own_id() {
    let write = Reply::Write {
        path: "made.txt",
        content: "from the worker\n",
    };
    let (call, lead) = worker_asked("approve-worker-write", write).await;
    assert_eq!(call["title"], "Write made.txt", "{call}");
    assert_eq!(call["kind"], "edit", "{call}");
    assert_eq!(
        call["content"],
        json!([{"type": "diff", "path": "made.txt", "oldText": null, "newText": "from the worker\n"}])
    );
    let id = call["toolCallId"].as_str().unwrap().to_owned();
    assert!(!lead.contains(&id), "{id} is a lead card: {lead:?}");
}

#[tokio::test]
async fn a_workers_command_is_stated_whole_as_an_execute() {
    let command = "mkdir -p one\nmkdir -p two";
    let shell = Reply::Call {
        name: "shell",
        arguments: json!({"command": command}),
    };
    let (call, lead) = worker_asked("approve-worker-command", shell).await;
    assert_eq!(call["title"], "mkdir -p one … (+1 more line)", "{call}");
    assert_eq!(call["kind"], "execute", "{call}");
    assert!(
        call["content"][0]["content"]["text"]
            .as_str()
            .is_some_and(|text| text.ends_with(&format!("$ {command}"))),
        "{call}"
    );
    assert_eq!(call["rawInput"]["command"], command, "{call}");
    let id = call["toolCallId"].as_str().unwrap().to_owned();
    assert!(!lead.contains(&id), "{id} is a lead card: {lead:?}");
}

#[tokio::test]
async fn a_worker_the_lead_waits_for_does_not_take_the_leads_card() {
    let write = Reply::Write {
        path: "made.txt",
        content: "from the worker\n",
    };
    let lead = vec![
        launch(json!({"subagent_type": "general", "background": false})),
        Reply::Text("lead moved on"),
    ];
    let (call, lead) = asked_from("approve-worker-waited", write, lead, false).await;
    assert_eq!(lead.len(), 1, "the lead's one card: {lead:?}");
    let id = call["toolCallId"].as_str().unwrap().to_owned();
    assert!(!lead.contains(&id), "{id} is the lead's card");
}
