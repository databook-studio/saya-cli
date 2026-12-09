use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

async fn new_session(client: &mut Client, cwd: &std::path::Path) -> String {
    client.initialize().await;
    let answer = client
        .call("session/new", json!({"cwd": cwd, "mcpServers": []}))
        .await;
    answer["result"]["sessionId"]
        .as_str()
        .unwrap_or_else(|| panic!("no session id: {answer}"))
        .to_owned()
}

fn prompt(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

fn chunk_text(note: &Value) -> Option<&str> {
    let update = &note["params"]["update"];
    (update["sessionUpdate"] == "agent_message_chunk")
        .then(|| update["content"]["text"].as_str())?
}

#[tokio::test]
async fn a_new_session_names_itself() {
    let rig = Rig::new("new", vec![]);
    let (_, id) = run(rig.settings("coding"), async |client| {
        new_session(client, &rig.folder).await
    })
    .await;
    assert!(!id.is_empty());
}

#[tokio::test]
async fn a_folder_that_is_not_absolute_and_real_is_invalid_params() {
    let rig = Rig::new("cwd", vec![]);
    let (_, answers) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let mut answers = Vec::new();
        for cwd in ["relative/dir", "/definitely/not/here"] {
            answers.push(
                client
                    .call("session/new", json!({"cwd": cwd, "mcpServers": []}))
                    .await,
            );
        }
        answers.push(client.call("session/new", json!({"mcpServers": []})).await);
        answers
    })
    .await;
    for answer in answers {
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
    }
}

#[tokio::test]
async fn client_mcp_servers_are_ignored() {
    let rig = Rig::new("mcp", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let server = json!({"name": "x", "command": "/bin/false", "args": [], "env": []});
        client
            .call(
                "session/new",
                json!({"cwd": rig.folder, "mcpServers": [server]}),
            )
            .await
    })
    .await;
    assert!(answer["result"]["sessionId"].is_string(), "{answer}");
}

#[tokio::test]
async fn a_prompt_streams_the_answer_before_it_stops() {
    let rig = Rig::new("stream", vec![Reply::Text("hello from the scripted model")]);
    let (_, (answer, notes)) = run(rig.settings("coding"), async |client| {
        let id = new_session(client, &rig.folder).await;
        let answer = client
            .call("session/prompt", prompt(&id, "say hello"))
            .await;
        (answer, client.notes.clone())
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    let said: String = notes.iter().filter_map(chunk_text).collect();
    assert_eq!(said, "hello from the scripted model");
    assert!(
        notes
            .iter()
            .all(|note| note["method"] == "session/update"
                && note["params"]["sessionId"].is_string()),
        "{notes:?}"
    );
}

#[tokio::test]
async fn a_prompt_for_a_session_that_does_not_exist_is_invalid_params() {
    let rig = Rig::new("unknown", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        client.call("session/prompt", prompt("nope", "hi")).await
    })
    .await;
    assert_eq!(answer["error"]["code"], -32602);
}

#[tokio::test]
async fn content_this_server_does_not_take_yet_is_refused_by_name() {
    let rig = Rig::new("blocks", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = new_session(client, &rig.folder).await;
        let params = json!({"sessionId": id, "prompt": [{"type": "audio", "data": "", "mimeType": "audio/wav"}]});
        client.call("session/prompt", params).await
    })
    .await;
    assert_eq!(answer["error"]["code"], -32602);
    assert!(
        answer["error"]["message"]
            .as_str()
            .unwrap()
            .contains("audio")
    );
}

#[tokio::test]
async fn a_second_prompt_while_one_runs_is_busy_and_the_first_still_answers() {
    let rig = Rig::new("busy", vec![Reply::Text("done")]);
    rig.provider.hold_first();
    let (_, (busy, first)) = run(rig.settings("coding"), async |client| {
        let id = new_session(client, &rig.folder).await;
        client
            .send(json!({"jsonrpc":"2.0","id":100,"method":"session/prompt","params":prompt(&id, "one")}))
            .await;
        while rig.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let busy = client.call("session/prompt", prompt(&id, "two")).await;
        rig.provider.release();
        let first = client.answer().await;
        (busy, first)
    })
    .await;
    assert_eq!(busy["error"]["code"], -32001, "{busy}");
    assert_eq!(first["id"], 100);
    assert_eq!(first["result"]["stopReason"], "end_turn", "{first}");
}

#[tokio::test]
async fn a_folder_with_no_workspace_still_opens_and_answers() {
    let rig = Rig::new("noworkspace", vec![Reply::Text("ok")]);
    let (_, (answer, bodies)) = run(rig.settings("coding"), async |client| {
        // The filesystem root cannot root a job: the session opens without a
        // workspace, as the full-screen surface's does.
        let id = new_session(client, std::path::Path::new("/")).await;
        let answer = client.call("session/prompt", prompt(&id, "hi")).await;
        (answer, rig.provider.bodies())
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    assert!(!bodies.is_empty());
}

#[tokio::test]
async fn two_sessions_over_one_folder_both_open() {
    let rig = Rig::new("twice", vec![]);
    let (_, answers) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let mut answers = Vec::new();
        for _ in 0..2 {
            answers.push(
                client
                    .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
                    .await,
            );
        }
        answers
    })
    .await;
    assert!(
        answers
            .iter()
            .all(|answer| answer["result"]["sessionId"].is_string()),
        "{answers:?}"
    );
}

#[tokio::test]
async fn more_than_four_open_sessions_are_refused() {
    let rig = Rig::new("limit", vec![]);
    let folders: Vec<_> = (0..5)
        .map(|n| {
            let folder = rig.root.join(format!("repo-{n}"));
            std::fs::create_dir(&folder).unwrap();
            folder
        })
        .collect();
    let (_, answers) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let mut answers = Vec::new();
        for folder in &folders {
            answers.push(
                client
                    .call("session/new", json!({"cwd": folder, "mcpServers": []}))
                    .await,
            );
        }
        answers
    })
    .await;
    assert!(
        answers[..4]
            .iter()
            .all(|answer| answer["result"]["sessionId"].is_string()),
        "{answers:?}"
    );
    assert!(answers[4]["error"].is_object(), "{}", answers[4]);
}

/// The same facts a session states, opened by the surface's own opener with no
/// protocol around it: what the first request is compared with.
struct Plain(std::sync::Arc<saya_agent::NoopEventSink>);

#[async_trait::async_trait]
impl crate::chat::ChatFront for Plain {
    fn sink(&self) -> std::sync::Arc<dyn saya_agent::AgentEventSink> {
        self.0.clone()
    }
    async fn ask(&self, _: &crate::chat::Question) -> crate::agent::tools::consent::Answer {
        crate::agent::tools::consent::Answer::Deny
    }
    fn emit(&self, _: crate::chat::ChatEvent) {}
}

#[tokio::test]
async fn the_first_request_is_the_one_the_surface_composes() {
    let rig = Rig::new("parity", vec![Reply::Text("one")]);
    let plain = Rig::new("parity-plain", vec![Reply::Text("one")]);
    let (_, id) = run(rig.settings("coding-acp"), async |client| {
        let id = new_session(client, &rig.folder).await;
        client
            .call("session/prompt", prompt(&id, "what is here?"))
            .await;
        id
    })
    .await;

    let settings = plain.settings("coding-plain");
    let parts = super::session::line_session(&settings, &id, &plain.folder).unwrap();
    let record = saya_store::RedactedSession {
        id: id.clone(),
        ..Default::default()
    };
    let front = std::sync::Arc::new(Plain(std::sync::Arc::new(saya_agent::NoopEventSink)));
    let opened = crate::interactive::session::line_chat::open_surface(parts, &record, front)
        .await
        .unwrap();
    let line = opened.into_line();
    line.chat().unwrap().send("what is here?".to_owned()).await;

    // The plan digest is over the folder's own path, so it is the one value
    // that legitimately differs between two folders.
    let normalise = |body: &str, rig: &Rig| {
        let body = body
            .replace(rig.folder.to_str().unwrap(), "<FOLDER>")
            .replace(rig.root.to_str().unwrap(), "<ROOT>");
        let at = body
            .find("plan_sha256")
            .expect("the request states its plan");
        let digest = at + "plan_sha256\\\":\\\"".len();
        format!("{}<DIGEST>{}", &body[..digest], &body[digest + 64..])
    };
    let acp = normalise(&rig.provider.bodies()[0], &rig);
    let direct = normalise(&plain.provider.bodies()[0], &plain);
    assert_eq!(
        acp, direct,
        "the protocol front changed what the model is sent"
    );
    line.chat().unwrap().quit().await.ok();
}
