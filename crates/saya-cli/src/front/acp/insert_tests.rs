//! `_saya/insertText`, end to end: the tool exists only for a host that
//! advertised the capability, and a model call becomes one request to the host
//! whose answer the model reads plainly.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Insert, run};
use crate::commands::coding::parent_turn_provider::Reply;

const TOOL: &str = "insert_into_editor";

/// A folder name no other rig of this process shares: a rig's lease outlives
/// its session for a moment, so a test that opens several uses a fresh one each.
fn fresh(label: &str) -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    format!(
        "{label}-{}",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}

fn flag() -> Value {
    json!({"_meta": {"saya": {"insertText": true}}})
}

async fn open(client: &mut Client, rig: &Rig, capabilities: Option<Value>) -> String {
    match capabilities {
        Some(capabilities) => client.initialize_with(capabilities).await,
        None => client.initialize().await,
    };
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"]
        .as_str()
        .unwrap_or_else(|| panic!("no session: {opened}"))
        .to_owned()
}

fn say(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

/// The tools the first request advertises, as `(name, description)` pairs.
async fn tools_with(label: &str, capabilities: Option<Value>) -> Vec<(String, String)> {
    let rig = Rig::new(&fresh(label), vec![Reply::Text("ok")]);
    let (_, bodies) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, capabilities).await;
        client.call("session/prompt", say(&id, "hello")).await;
        rig.provider.bodies()
    })
    .await;
    let body: Value = serde_json::from_str(&bodies[0]).unwrap();
    body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| {
            let function = tool.get("function").unwrap_or(tool);
            (
                function["name"].as_str().unwrap().to_owned(),
                function["description"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn without_the_client_flag_the_tool_list_is_unchanged() {
    let plain = tools_with("ins-plain", None).await;
    assert!(plain.iter().all(|(name, _)| name != TOOL), "{plain:?}");
    for other in [
        json!({}),
        json!({"_meta": {"saya": {"insertText": false}}}),
        json!({"_meta": {"saya": {"insertText": "true"}}}),
        json!({"_meta": {"other": {"insertText": true}}}),
    ] {
        let tools = tools_with("ins-other", Some(other.clone())).await;
        assert_eq!(tools, plain, "{other}");
    }
}

#[tokio::test]
async fn with_the_flag_the_tool_is_appended_last_and_nothing_else_changes() {
    let plain = tools_with("ins-base", None).await;
    let with = tools_with("ins-flag", Some(flag())).await;
    assert_eq!(with.len(), plain.len() + 1);
    assert_eq!(
        &with[..plain.len()],
        &plain[..],
        "the existing list is a prefix"
    );
    let (name, description) = &with[plain.len()];
    assert_eq!(name, TOOL);
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    assert!(description.len() <= crate::perf_guard::TOOL_DESCRIPTION_CAP);
    assert!(description.len() <= 240, "short: {description}");
}

/// The status and text of the host-facing report that settles the insert call.
async fn reported(reply: Insert) -> (String, String) {
    let rig = Rig::new(
        &fresh("ins-report"),
        vec![
            Reply::Call {
                name: TOOL,
                arguments: json!({"text": "SELECT 5"}),
            },
            Reply::Text("done"),
        ],
    );
    let (_, notes) = run(rig.settings("coding"), async |client| {
        client.inserts.push_back(reply);
        let id = open(client, &rig, Some(flag())).await;
        client.call("session/prompt", say(&id, "put it in")).await;
        client.notes.clone()
    })
    .await;
    let update = notes
        .iter()
        .map(|note| &note["params"]["update"])
        .find(|update| {
            update["sessionUpdate"] == "tool_call_update" && update["status"] != "in_progress"
        })
        .unwrap_or_else(|| panic!("no settling update: {notes:?}"));
    (
        update["status"].as_str().unwrap().to_owned(),
        update["content"][0]["content"]["text"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    )
}

#[tokio::test]
async fn the_host_is_shown_the_real_outcome_of_the_insertion() {
    let (status, text) = reported(Insert::Applied(true)).await;
    assert_eq!(
        (status.as_str(), text.as_str()),
        ("completed", "inserted into the editor")
    );
    let (status, text) = reported(Insert::Applied(false)).await;
    assert_eq!(status, "failed");
    assert!(text.contains("the editor declined"), "{text}");
    for reply in [Insert::Error, Insert::Malformed] {
        let (status, text) = reported(reply.clone()).await;
        assert_eq!(status, "failed", "{reply:?}");
        assert!(
            text.contains("could not insert the text"),
            "{reply:?}: {text}"
        );
    }
}

async fn called(replies: Vec<Insert>, arguments: Value) -> (Vec<Value>, Vec<String>, Vec<Value>) {
    let rig = Rig::new(
        &fresh("ins-call"),
        vec![
            Reply::Call {
                name: TOOL,
                arguments,
            },
            Reply::Text("done"),
        ],
    );
    let (_, out) = run(rig.settings("coding"), async |client| {
        client.inserts.extend(replies);
        let id = open(client, &rig, Some(flag())).await;
        let answer = client.call("session/prompt", say(&id, "put it in")).await;
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        (
            client.inserted.clone(),
            rig.provider.bodies(),
            client.asked.clone(),
        )
    })
    .await;
    out
}

#[tokio::test]
async fn a_model_call_becomes_one_request_to_the_host_and_applied_true_is_reported() {
    let args = json!({"text": "SELECT 1", "language": "sql", "target": "newCell"});
    let (inserted, bodies, asked) = called(vec![Insert::Applied(true)], args).await;
    assert_eq!(inserted.len(), 1, "{inserted:?}");
    let params = &inserted[0]["params"];
    assert_eq!(inserted[0]["method"], "_saya/insertText");
    assert_eq!(params["text"], "SELECT 1");
    assert_eq!(params["language"], "sql");
    assert_eq!(params["target"], "newCell");
    assert!(
        params["sessionId"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
    assert!(
        bodies[1].contains("the editor inserted the text"),
        "{}",
        bodies[1]
    );
    assert!(
        asked.is_empty(),
        "inserting text asks no permission and runs nothing"
    );
}

#[tokio::test]
async fn the_target_defaults_to_the_cursor_and_no_language_is_invented() {
    let (inserted, _, _) = called(vec![], json!({"text": "SELECT 2"})).await;
    let params = &inserted[0]["params"];
    assert_eq!(params["target"], "cursor");
    assert!(params.get("language").is_none(), "{params}");
}

#[tokio::test]
async fn applied_false_is_reported_to_the_model_plainly() {
    let (inserted, bodies, _) =
        called(vec![Insert::Applied(false)], json!({"text": "SELECT 3"})).await;
    assert_eq!(inserted.len(), 1);
    assert!(bodies[1].contains("declined"), "{}", bodies[1]);
    assert!(!bodies[1].contains("the editor inserted the text"));
}

#[tokio::test]
async fn a_host_that_errors_or_answers_badly_is_reported_as_a_failure() {
    for reply in [Insert::Error, Insert::Malformed] {
        let (_, bodies, _) = called(vec![reply.clone()], json!({"text": "SELECT 4"})).await;
        assert!(
            bodies[1].contains("could not insert the text"),
            "{reply:?}: {}",
            bodies[1]
        );
    }
}

#[tokio::test]
async fn bad_arguments_never_reach_the_host() {
    for arguments in [
        json!({"text": "x", "target": "sideways"}),
        json!({"text": "x", "language": "not a language!"}),
        json!({"target": "cursor"}),
        json!({"text": "x".repeat(70 * 1024)}),
        json!({"text": "x", "extra": 1}),
    ] {
        let (inserted, bodies, _) = called(vec![], arguments.clone()).await;
        assert!(inserted.is_empty(), "{arguments}");
        assert!(
            bodies[1].contains("failed") || bodies[1].contains("invalid"),
            "{arguments}: {}",
            bodies[1]
        );
    }
}
