//! What the model is told after a call was not allowed: that a person said no,
//! or else the policy's own words.

use serde_json::json;

use super::super::fixture::Rig;
use super::super::test_client::{Perm, run};
use super::{open, prompt};
use crate::commands::coding::parent_turn_provider::Reply;

const PERSON: &str = "the user rejected this call";
const POLICY: &str = "tool call denied by approval policy";

/// Runs one shell call, answering its question with `perm`, and returns what
/// the next request told the model.
async fn told(label: &str, perm: Perm) -> String {
    let call = Reply::Call {
        name: "shell",
        arguments: json!({"command": "mkdir -p one"}),
    };
    let rig = Rig::new(label, vec![call, Reply::Text("done")]);
    run(rig.settings("coding"), async |client| {
        client.policy.push_back(perm);
        let (id, _) = open(client, &rig).await;
        prompt(client, &id).await;
    })
    .await;
    rig.provider.bodies().pop().unwrap().to_string()
}

#[tokio::test]
async fn a_rejection_says_the_user_said_no_and_to_leave_the_change_alone() {
    let told = told("said-no", Perm::Select("reject_once")).await;
    assert!(told.contains(PERSON), "{told}");
    assert!(
        told.contains("Do not make the same change another way"),
        "{told}"
    );
    assert!(!told.contains(POLICY), "{told}");
}

/// The one tool call's last state, live and in the loaded chat.
async fn marked(label: &str, perm: Perm) -> [serde_json::Value; 2] {
    let call = Reply::Call {
        name: "shell",
        arguments: json!({"command": "mkdir -p one"}),
    };
    let rig = Rig::new(label, vec![call, Reply::Text("done")]);
    let (_, (id, live)) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(perm);
        let (id, _) = open(client, &rig).await;
        prompt(client, &id).await;
        let mut updates = client.notes.iter().map(|note| &note["params"]["update"]);
        let live = updates.rfind(|update| update["sessionUpdate"] == "tool_call_update");
        (id, live.unwrap().clone())
    })
    .await;
    let (_, replayed) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let load = json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []});
        client.call("session/load", load).await;
        let mut updates = client.notes.iter().map(|note| &note["params"]["update"]);
        let call = updates.find(|update| update["sessionUpdate"] == "tool_call");
        call.unwrap().clone()
    })
    .await;
    [live, replayed]
}

#[tokio::test]
async fn a_call_the_person_said_no_to_is_marked_so() {
    for call in marked("marked-no", Perm::Select("reject_once")).await {
        assert_eq!(call["status"], "failed", "{call}");
        assert_eq!(call["_meta"]["saya"]["rejected"], true, "{call}");
    }
    for call in marked("marked-error", Perm::Error(-32601)).await {
        assert_eq!(call["status"], "failed", "{call}");
        assert!(call["_meta"]["saya"].get("rejected").is_none(), "{call}");
    }
}

#[tokio::test]
async fn a_client_that_cannot_answer_is_not_a_person_saying_no() {
    let told = told("no-answer", Perm::Error(-32601)).await;
    assert!(told.contains(POLICY), "{told}");
    assert!(!told.contains(PERSON), "{told}");
}
