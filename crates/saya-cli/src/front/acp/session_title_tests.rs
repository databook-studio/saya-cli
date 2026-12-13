//! A session's title, sent to the host once the session has one: the same
//! words `session/list` shows (the first question, one redacted line).

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

fn prompt(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn titles(notes: &[Value]) -> Vec<Value> {
    notes
        .iter()
        .map(|note| &note["params"]["update"])
        .filter(|update| update["sessionUpdate"] == "session_info_update")
        .cloned()
        .collect()
}

#[tokio::test]
async fn the_first_answered_prompt_sends_the_title_once() {
    let rig = Rig::new("title", vec![Reply::Text("one"), Reply::Text("two")]);
    let (_, (after_first, after_second, listed)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .call("session/prompt", prompt(&id, "tidy the parser\nplease"))
            .await;
        let after_first = titles(&client.notes);
        client
            .call("session/prompt", prompt(&id, "and again"))
            .await;
        let after_second = titles(&client.notes);
        let listed = client
            .call("session/list", json!({"cwd": rig.folder}))
            .await;
        (after_first, after_second, listed)
    })
    .await;
    assert_eq!(after_first.len(), 1, "{after_first:?}");
    assert_eq!(after_first[0]["title"], "tidy the parser");
    assert_eq!(after_second, after_first, "the title is sent once");
    assert_eq!(listed["result"]["sessions"][0]["title"], "tidy the parser");
}

#[tokio::test]
async fn a_session_that_only_ran_a_built_in_has_no_title() {
    let rig = Rig::new("title-none", vec![]);
    let (_, sent) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", prompt(&id, "/help")).await;
        titles(&client.notes)
    })
    .await;
    assert!(sent.is_empty(), "{sent:?}");
}
