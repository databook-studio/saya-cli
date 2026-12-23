//! A rewind never restores past a state that was not captured, a prompt that
//! failed can be named, an automatic review does not undo the request it
//! follows, and a stopped chat still has a title.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

async fn open(client: &mut Client, rig: &Rig) -> String {
    for _ in 0..8 {
        client.policy.push_back(Perm::Select("allow_once"));
    }
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn say(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

async fn rewind(client: &mut Client, session: &str, n: usize, scope: &str, dry: bool) -> Value {
    let params = json!({
        "sessionId": session, "messageId": format!("msg-{n}"), "scope": scope, "dryRun": dry
    });
    client.call("_saya/rewind", params).await
}

fn write(content: &'static str) -> Reply {
    Reply::Write {
        path: "out.txt",
        content,
    }
}

fn file(rig: &Rig) -> String {
    std::fs::read_to_string(rig.folder.join("out.txt")).unwrap()
}

#[tokio::test]
async fn a_state_that_was_not_captured_is_refused_not_guessed() {
    let script = vec![
        write("one"),
        Reply::Text("wrote one"),
        Reply::Text("an answer"),
        Reply::Text("another"),
        Reply::Text("after"),
    ];
    let rig = Rig::new("mf-gap", script);
    run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", say(&id, "make it one")).await;
        // Too large to checkpoint: the state at message 2 is unknown.
        std::fs::write(rig.folder.join("out.txt"), vec![b'x'; 9 * 1024 * 1024]).unwrap();
        client.call("session/prompt", say(&id, "a question")).await;
        for (scope, dry) in [("files", true), ("files", false), ("both", false)] {
            let refused = rewind(client, &id, 2, scope, dry).await;
            assert!(
                refused["error"]["message"]
                    .as_str()
                    .is_some_and(|words| words.contains("could not be checkpointed")),
                "{scope} {dry}: {refused}"
            );
        }
        // Capturable again from message 3, which is uncut and third.
        std::fs::write(rig.folder.join("out.txt"), "one").unwrap();
        let next = client.call("session/prompt", say(&id, "and now")).await;
        assert_eq!(next["result"]["_meta"]["saya"]["messageId"], "msg-3");
        let refused = rewind(client, &id, 2, "files", true).await;
        assert!(refused["error"].is_object(), "{refused}");
        let known = rewind(client, &id, 3, "files", true).await;
        assert!(known["result"].is_object(), "{known}");
        let before = rewind(client, &id, 1, "files", true).await;
        assert!(before["result"].is_object(), "{before}");
    })
    .await;
    assert_eq!(file(&rig), "one");
}

#[tokio::test]
async fn a_prompt_that_ends_in_an_error_states_its_message_id() {
    let script = vec![Reply::Status(401), Reply::Text("done")];
    let rig = Rig::new("mf-id", script);
    run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let refused = client.call("session/prompt", say(&id, "do it")).await;
        assert_eq!(refused["error"]["data"]["messageId"], "msg-1", "{refused}");
        assert!(refused["error"]["data"]["reason"].is_string(), "{refused}");
        let undone = rewind(client, &id, 1, "conversation", true).await;
        assert!(undone["result"].is_object(), "{undone}");
    })
    .await;
}

#[tokio::test]
async fn a_cancelled_review_leaves_the_request_answered() {
    const PARTIAL: &[&str] = &["half ", "a ", "review ", "a ", "b ", "c ", "d ", "e ", "f "];
    let script = vec![
        write("one"),
        Reply::Text("wrote one"),
        Reply::Chunks(PARTIAL),
        Reply::Text("after"),
    ];
    let rig = Rig::new("mf-review", script);
    rig.append_config("config.toml", "[ai.review]\nauto = \"after_changes\"\n");
    // A review is only offered in a git checkout.
    let git = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&rig.folder)
        .status()
        .expect("git runs");
    assert!(git.success());
    let (_, (stopped, bodies, id)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let pending = client
            .begin("session/prompt", say(&id, "make it one"))
            .await;
        while !client.notes.iter().any(|note| {
            note["params"]["update"]["content"]["text"]
                .as_str()
                .is_some_and(|text| text.starts_with("half"))
        }) {
            client.pump().await;
        }
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        let stopped = client.finish(pending).await;
        client.call("session/prompt", say(&id, "and now")).await;
        (stopped, rig.provider.bodies(), id)
    })
    .await;
    assert_eq!(stopped["result"]["stopReason"], "cancelled", "{stopped}");
    let saved = std::fs::read(rig.root.join("sessions").join(format!("{id}.json"))).unwrap();
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["turns"][0]["user"], "make it one", "{saved}");
    assert!(saved["turns"][0].get("ended").is_none(), "{saved}");
    let last: Value = serde_json::from_str(bodies.last().unwrap()).unwrap();
    let first_answer = last["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["role"] == "assistant")
        .unwrap()
        .to_string();
    assert!(!first_answer.contains("not finished"), "{first_answer}");
}

#[tokio::test]
async fn a_chat_whose_only_turn_failed_still_has_a_title() {
    let rig = Rig::new("mf-title", vec![Reply::Status(401)]);
    run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .call("session/prompt", say(&id, "do the thing"))
            .await;
        assert!(
            client.notes.iter().any(|note| {
                note["params"]["update"]["sessionUpdate"] == "session_info_update"
                    && note["params"]["update"]["title"] == "do the thing"
            }),
            "{:?}",
            client.notes
        );
        let listed = client
            .call("session/list", json!({"cwd": rig.folder}))
            .await;
        assert_eq!(
            listed["result"]["sessions"][0]["title"], "do the thing",
            "{listed}"
        );
    })
    .await;
}
