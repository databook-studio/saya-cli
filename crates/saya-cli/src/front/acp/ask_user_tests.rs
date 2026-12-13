//! `_saya/askUser`, end to end: the tool exists only for a host that
//! advertised the capability, a model call becomes one bounded request to the
//! host, and the host's answer (or a dismissal) goes back to the model.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Ask, Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

const TOOL: &str = "ask_user";

fn fresh(label: &str) -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    format!(
        "{label}-{}",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}

fn flag() -> Value {
    json!({"_meta": {"saya": {"askUser": true}}})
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
    let plain = tools_with("ask-plain", None).await;
    assert!(plain.iter().all(|(name, _)| name != TOOL), "{plain:?}");
    for other in [
        json!({}),
        json!({"_meta": {"saya": {"askUser": false}}}),
        json!({"_meta": {"saya": {"askUser": "true"}}}),
        json!({"_meta": {"other": {"askUser": true}}}),
    ] {
        let tools = tools_with("ask-other", Some(other.clone())).await;
        assert_eq!(tools, plain, "{other}");
    }
}

#[tokio::test]
async fn with_the_flag_the_tool_is_appended_last_and_nothing_else_changes() {
    let plain = tools_with("ask-base", None).await;
    let with = tools_with("ask-flag", Some(flag())).await;
    assert_eq!(with.len(), plain.len() + 1);
    assert_eq!(&with[..plain.len()], &plain[..], "a prefix of the old list");
    let (name, description) = &with[plain.len()];
    assert_eq!(name, TOOL);
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    assert!(description.len() <= crate::perf_guard::TOOL_DESCRIPTION_CAP);
    assert!(description.len() <= 240, "short: {description}");
    let both = json!({"_meta": {"saya": {"askUser": true, "insertText": true}}});
    let tools = tools_with("ask-both", Some(both)).await;
    let names: Vec<&str> = tools.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(&names[names.len() - 2..], ["insert_into_editor", TOOL]);
}

async fn called(replies: Vec<Ask>, arguments: Value) -> (Vec<Value>, Vec<String>) {
    let rig = Rig::new(
        &fresh("ask-call"),
        vec![
            Reply::Call {
                name: TOOL,
                arguments,
            },
            Reply::Text("done"),
        ],
    );
    let (_, out) = run(rig.settings("coding"), async |client| {
        client.answers.extend(replies);
        let id = open(client, &rig, Some(flag())).await;
        let answer = client.call("session/prompt", say(&id, "which?")).await;
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        (client.questions.clone(), rig.provider.bodies())
    })
    .await;
    out
}

#[tokio::test]
async fn a_model_call_becomes_one_request_and_the_answer_reaches_the_model() {
    let args = json!({
        "question": "Which color?",
        "options": [
            {"label": "Blue", "description": "calm"},
            {"label": "Red"}
        ],
        "allowFreeText": false
    });
    let (questions, bodies) = called(vec![Ask::Answer("Blue")], args).await;
    assert_eq!(questions.len(), 1, "{questions:?}");
    assert_eq!(questions[0]["method"], "_saya/askUser");
    let params = &questions[0]["params"];
    assert_eq!(params["question"], "Which color?");
    assert_eq!(params["allowFreeText"], false);
    assert_eq!(
        params["options"],
        json!([
            {"label": "Blue", "description": "calm"},
            {"label": "Red", "description": ""}
        ])
    );
    assert!(
        params["sessionId"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
    assert!(bodies[1].contains("Blue"), "{}", bodies[1]);
}

#[tokio::test]
async fn options_are_optional_and_free_text_is_allowed_by_default() {
    let (questions, bodies) = called(
        vec![Ask::Answer("the green one")],
        json!({"question": "Which?"}),
    )
    .await;
    let params = &questions[0]["params"];
    assert_eq!(params["options"], json!([]));
    assert_eq!(params["allowFreeText"], true);
    assert!(bodies[1].contains("the green one"), "{}", bodies[1]);
}

#[tokio::test]
async fn a_dismissed_question_reads_cancelled_to_the_model() {
    let (_, bodies) = called(vec![Ask::Cancelled], json!({"question": "Which?"})).await;
    assert!(bodies[1].contains("cancelled"), "{}", bodies[1]);
}

#[tokio::test]
async fn a_host_that_errors_or_answers_badly_is_a_failed_call() {
    for reply in [Ask::Error, Ask::Malformed] {
        let (_, bodies) = called(vec![reply.clone()], json!({"question": "Which?"})).await;
        assert!(
            bodies[1].contains("could not ask the user"),
            "{reply:?}: {}",
            bodies[1]
        );
    }
}

#[tokio::test]
async fn the_bounds_are_enforced_before_anything_is_sent() {
    let long = "q".repeat(1001);
    let seven: Vec<Value> = (0..7).map(|n| json!({"label": format!("o{n}")})).collect();
    for arguments in [
        json!({"question": long}),
        json!({"question": "Which?", "options": seven}),
        json!({"question": ""}),
        json!({"options": []}),
        json!({"question": "Which?", "options": [{"description": "no label"}]}),
        json!({"question": "Which?", "extra": 1}),
    ] {
        let (questions, bodies) = called(vec![Ask::Answer("x")], arguments.clone()).await;
        assert!(questions.is_empty(), "{arguments}: {questions:?}");
        assert!(
            bodies[1].contains("invalid tool arguments") || bodies[1].contains("not supported"),
            "{arguments}: {}",
            bodies[1]
        );
    }
}

#[tokio::test]
async fn six_options_and_a_thousand_characters_are_the_limits_that_pass() {
    let six: Vec<Value> = (0..6).map(|n| json!({"label": format!("o{n}")})).collect();
    let question = "q".repeat(1000);
    let (questions, _) = called(
        vec![Ask::Answer("o1")],
        json!({"question": question, "options": six}),
    )
    .await;
    assert_eq!(questions.len(), 1);
}

#[tokio::test]
async fn cancelling_the_turn_cancels_the_question() {
    let rig = Rig::new(
        &fresh("ask-cancel"),
        vec![
            Reply::Call {
                name: TOOL,
                arguments: json!({"question": "Which?"}),
            },
            Reply::Text("done"),
        ],
    );
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.answers.push_back(Ask::Hold);
        let id = open(client, &rig, Some(flag())).await;
        client
            .send(
                json!({"jsonrpc":"2.0","id":90,"method":"session/prompt","params":say(&id, "go")}),
            )
            .await;
        while client.questions.is_empty() {
            let frame = client.frame().await.expect("the server is there");
            if frame.get("method").is_some() && frame.get("id").is_some() {
                client.answer_server_request(&frame).await;
            }
        }
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        client.answer().await
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "cancelled", "{answer}");
}
