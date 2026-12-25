//! `_saya/reminder`, end to end: the tool exists only for a host that
//! advertised it, is the last one, and leaves every other byte as it was.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

const TOOL: &str = "reminder";

fn fresh(label: &str) -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{label}-{next}")
}

fn flag() -> Value {
    json!({"_meta": {"saya": {"reminders": true}}})
}

async fn open(client: &mut Client, rig: &Rig, capabilities: Value) -> String {
    client.initialize_with(capabilities).await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"]
        .as_str()
        .unwrap_or_else(|| panic!("no session: {opened}"))
        .to_owned()
}

fn say(session: &str) -> Value {
    said(session, "hello")
}

fn said(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

fn names(body: &str) -> Vec<String> {
    let body: Value = serde_json::from_str(body).unwrap();
    let tools = body["tools"].as_array().unwrap().iter();
    tools
        .map(|tool| {
            let function = tool.get("function").unwrap_or(tool);
            function["name"].as_str().unwrap().to_owned()
        })
        .collect()
}

fn without_digests(body: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    for character in body.chars().chain(['\0']) {
        if character.is_ascii_hexdigit() {
            run.push(character);
            continue;
        }
        // Digests, and the clock-named snapshot.
        out.push_str(if run.len() >= 10 { "DIGEST" } else { &run });
        run.clear();
        out.push(character);
    }
    out.pop();
    out
}

/// The first request of a turn, in `mode`.
async fn first_body(label: &str, capabilities: Value, mode: Option<&str>) -> String {
    let rig = Rig::new(&fresh(label), vec![Reply::Text("ok")]);
    let (_, bodies) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, capabilities).await;
        if let Some(mode) = mode {
            let params = json!({"sessionId": id, "modeId": mode});
            client.call("session/set_mode", params).await;
        }
        client.call("session/prompt", say(&id)).await;
        rig.provider.bodies()
    })
    .await;
    // Two rigs differ by their folder and by the digests the run takes of it.
    // The folder as the request writes it: Windows separators are escaped there.
    let folder = json!(rig.folder.to_string_lossy()).to_string();
    without_digests(&bodies[0].replace(folder.trim_matches('"'), "FOLDER"))
}

#[tokio::test]
async fn without_the_flag_the_request_is_byte_for_byte_what_it_was() {
    let plain = first_body("rem-plain", json!({}), None).await;
    for other in [
        json!({"_meta": {"saya": {"reminders": false}}}),
        json!({"_meta": {"saya": {"reminders": "true"}}}),
        json!({"_meta": {"other": {"reminders": true}}}),
    ] {
        let body = first_body("rem-off", other.clone(), None).await;
        assert_eq!(body, plain, "{other}");
    }
    assert!(!plain.contains("\"reminder\""), "{plain}");
}

#[tokio::test]
async fn the_tool_is_offered_last_in_every_mode_and_after_the_other_host_tools() {
    for mode in [None, Some("accept-edits"), Some("read-only"), Some("plan")] {
        let tools = names(&first_body("rem-mode", flag(), mode).await);
        assert_eq!(tools.last().unwrap(), TOOL, "{mode:?}: {tools:?}");
    }
    let all = json!({"_meta": {"saya":
        {"reminders": true, "insertText": true, "askUser": true}}});
    let tools = names(&first_body("rem-all", all, None).await);
    assert_eq!(&tools[tools.len() - 2..], ["ask_user", TOOL]);
}

#[tokio::test]
async fn the_engine_advertises_the_version_it_speaks() {
    let rig = Rig::new(&fresh("rem-cap"), vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.initialize().await
    })
    .await;
    let saya = &answer["result"]["agentCapabilities"]["_meta"]["saya"];
    assert_eq!(saya["reminders"], json!({"version": 1}));
}

#[tokio::test]
async fn a_tools_allow_list_that_leaves_it_out_takes_it_away() {
    let rig = Rig::new(&fresh("rem-allow"), vec![Reply::Text("ok")]);
    rig.write_config("config.toml", "[tools]\nallow = [\"read\"]\n");
    let (_, bodies) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, flag()).await;
        client.call("session/prompt", say(&id)).await;
        rig.provider.bodies()
    })
    .await;
    assert!(!names(&bodies[0]).iter().any(|name| name == TOOL));
}

#[tokio::test]
async fn a_helper_is_not_given_the_tool() {
    let rig = Rig::new(
        &fresh("rem-helper"),
        vec![
            Reply::Call {
                name: "helpers",
                arguments: json!({"description": "look", "prompt": "look around",
                                  "subagent_type": "general"}),
            },
            Reply::Text("helper done"),
            Reply::Text("done"),
        ],
    );
    let (_, bodies) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, flag()).await;
        client
            .call(
                "session/prompt",
                said(&id, "use a helper to find where the tracked file is"),
            )
            .await;
        rig.provider.bodies()
    })
    .await;
    assert!(bodies.len() >= 3, "the helper ran: {}", bodies[1]);
    assert_eq!(names(&bodies[0]).last().unwrap(), TOOL);
    let helper = names(&bodies[1]);
    assert!(!helper.iter().any(|name| name == TOOL), "{helper:?}");
}

#[path = "reminder_tests/calls.rs"]
mod calls;
#[path = "reminder_tests/transcript.rs"]
mod transcript;
