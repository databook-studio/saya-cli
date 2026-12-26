//! Recorded transcripts of an MCP tool call put to the editor: one approved,
//! one rejected. Replayed against the engine like every other transcript.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use super::transcript_tests::{Keep, check, normalised_keeping, without_database_capabilities};
use crate::commands::coding::parent_turn_provider::Reply;

fn configure(rig: &Rig) {
    let binary = crate::mcp::client::fixture::server_binary("acp mcp call transcript");
    rig.write_config(
        "config.toml",
        &format!(
            "[mcp_servers.alpha]\ncommand = '{}'\nstartup_timeout_ms = 20000\n\
             call_timeout_ms = 20000\n",
            binary.display()
        ),
    );
}

fn echo() -> Reply {
    Reply::Call {
        name: "mcp__alpha__echo",
        arguments: json!({"text": "hello"}),
    }
}

async fn session(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn say(id: &str) -> Value {
    json!({"sessionId": id, "prompt": [{"type": "text", "text": "echo it"}]})
}

fn recorded(client: &Client, id: &str, rig: &Rig) -> Value {
    let keep = Keep {
        choices: true,
        ..Keep::default()
    };
    let text = normalised_keeping(client, id, &rig.folder, keep).to_string();
    without_database_capabilities(serde_json::from_str(&text).unwrap())
}

#[tokio::test]
async fn an_approved_mcp_call_transcript_is_stable() {
    let rig = Rig::new("f1-allow", vec![echo(), Reply::Text("done")]);
    configure(&rig);
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = session(client, &rig).await;
        client.call("session/prompt", say(&id)).await;
        recorded(client, &id, &rig)
    })
    .await;
    check("f1_mcp_allowed", &transcript);
}

#[tokio::test]
async fn the_question_names_the_server_and_the_tools_own_title() {
    let rig = Rig::new("f1-named", vec![echo(), Reply::Text("done")]);
    configure(&rig);
    let (_, asked) = run(rig.settings("coding"), async |client| {
        let id = session(client, &rig).await;
        client.call("session/prompt", say(&id)).await;
        client.asked[0]["params"].clone()
    })
    .await;
    assert_eq!(
        asked["_meta"]["saya"]["mcp"],
        json!({"server": "alpha", "tool": "echo", "title": "Echo\u{fffd} it"})
    );
    let call = &asked["toolCall"];
    assert_eq!(call["title"], "mcp__alpha__echo with {\"text\":\"hello\"}");
    let told = call["content"].to_string();
    assert!(
        told.contains("MCP server: alpha, a program on this computer"),
        "{told}"
    );
    assert!(
        told.contains("the server calls this tool: Echo\u{fffd} it"),
        "{told}"
    );
}

#[tokio::test]
async fn a_rejected_mcp_call_transcript_is_stable() {
    let rig = Rig::new("f1-reject", vec![echo(), Reply::Text("done")]);
    configure(&rig);
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("reject_once"));
        let id = session(client, &rig).await;
        client.call("session/prompt", say(&id)).await;
        recorded(client, &id, &rig)
    })
    .await;
    check("f1_mcp_rejected", &transcript);
}

#[tokio::test]
async fn allowing_an_mcp_tool_for_the_session_is_not_asked_again() {
    let rig = Rig::new(
        "f1-always",
        vec![echo(), Reply::Text("one"), echo(), Reply::Text("two")],
    );
    configure(&rig);
    let (_, asked) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_always"));
        let id = session(client, &rig).await;
        client.call("session/prompt", say(&id)).await;
        client.call("session/prompt", say(&id)).await;
        client.asked.len()
    })
    .await;
    assert_eq!(asked, 1, "the saved grant answers the second call");
}

#[tokio::test]
async fn an_mcp_call_is_put_to_the_client_and_runs_when_allowed() {
    let rig = Rig::new("mcp-allow", vec![echo(), Reply::Text("done")]);
    configure(&rig);
    let (_, (asked, failed)) = run(rig.settings("coding"), async |client| {
        let id = session(client, &rig).await;
        client.policy.push_back(Perm::Select("allow_once"));
        client.call("session/prompt", say(&id)).await;
        (client.asked.clone(), failure(client))
    })
    .await;
    assert_eq!(asked.len(), 1, "one permission request: {asked:?}");
    let ids: Vec<&Value> = asked[0]["params"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| &option["optionId"])
        .collect();
    assert_eq!(ids, ["allow_once", "allow_always", "reject_once"]);
    assert_eq!(failed, None, "the approved call ran");
}

#[tokio::test]
async fn a_rejected_mcp_call_is_declined_after_asking() {
    let rig = Rig::new("mcp-reject", vec![echo(), Reply::Text("done")]);
    configure(&rig);
    let (_, (asked, failed)) = run(rig.settings("coding"), async |client| {
        let id = session(client, &rig).await;
        client.policy.push_back(Perm::Select("reject_once"));
        client.call("session/prompt", say(&id)).await;
        (client.asked.len(), failure(client))
    })
    .await;
    assert_eq!(asked, 1);
    assert!(failed.is_some_and(|text| text.contains("approval")));
}

/// The text of the first failed tool update a prompt produced.
fn failure(client: &Client) -> Option<String> {
    client
        .notes
        .iter()
        .map(|note| &note["params"]["update"])
        .find(|update| {
            update["sessionUpdate"] == "tool_call_update" && update["status"] == "failed"
        })
        .map(|update| update["content"][0]["content"]["text"].to_string())
}
