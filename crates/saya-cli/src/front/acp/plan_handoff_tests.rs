//! An approved plan is carried out by the same prompt, as a turn of its own
//! that records the approval rather than words the person typed.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

const PLAN: &str = "1. write out.txt";

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

async fn mode(client: &mut Client, id: &str, mode: &str) {
    let params = json!({"sessionId": id, "modeId": mode});
    client.call("session/set_mode", params).await;
}

fn say(id: &str, text: &str) -> Value {
    json!({"sessionId": id, "prompt": [{"type": "text", "text": text}]})
}

fn said(client: &Client, tag: &str) -> Vec<(String, Value)> {
    (client.notes.iter())
        .map(|note| note["params"]["update"].clone())
        .filter(|update| update["sessionUpdate"] == tag)
        .map(|update| {
            let text = update["content"]["text"].as_str().unwrap_or("").to_owned();
            (text, update["_meta"]["saya"].clone())
        })
        .collect()
}

fn write() -> Reply {
    Reply::Write {
        path: "out.txt",
        content: "hello",
    }
}

#[tokio::test]
async fn approving_carries_the_plan_out_in_the_same_prompt() {
    let rig = Rig::new(
        "handoff",
        vec![Reply::Text(PLAN), write(), Reply::Text("written")],
    );
    let (_, (answer, live, replayed)) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("approve_plan"));
        let id = open(client, &rig).await;
        mode(client, &id, "accept-edits").await;
        mode(client, &id, "plan").await;
        let answer = client.call("session/prompt", say(&id, "plan it")).await;
        let live = said(client, "agent_message_chunk");
        client.call("session/close", json!({"sessionId": id})).await;
        client.notes.clear();
        let load = json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []});
        client.call("session/load", load).await;
        (answer, live, said(client, "user_message_chunk"))
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    assert_eq!(
        std::fs::read_to_string(rig.folder.join("out.txt")).unwrap(),
        "hello"
    );
    // Both turns' calls are counted.
    assert_eq!(
        answer["result"]["_meta"]["saya"]["turnUsage"]["inputTokens"], 30,
        "{answer}"
    );
    let live: String = live.into_iter().map(|(text, _)| text).collect();
    assert_eq!(live, format!("{PLAN}\n\nwritten"));
    let bodies = rig.provider.bodies();
    assert!(bodies[1].contains("Carry it out now"), "{}", bodies[1]);
    assert_eq!(replayed[1].0, "[Plan approved]", "{replayed:?}");
    assert_eq!(replayed[1].1["kind"], "planApproved", "{replayed:?}");
    assert!(replayed[0].1["kind"].is_null(), "{replayed:?}");
}

#[tokio::test]
async fn a_cancel_stops_the_carrying_out() {
    let rig = Rig::new(
        "handoff-cancel",
        vec![Reply::Text(PLAN), write(), Reply::Text("written")],
    );
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("approve_plan"));
        client.policy.push_back(Perm::Hold);
        let id = open(client, &rig).await;
        mode(client, &id, "plan").await;
        let asked = client.begin("session/prompt", say(&id, "plan it")).await;
        while client.asked.len() < 2 {
            client.pump().await;
        }
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        client.finish(asked).await
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "cancelled", "{answer}");
    assert!(!rig.folder.join("out.txt").exists());
}
