//! What a person attaches to a prompt reaches the request, whatever it rides
//! with; what does not is said to the client.

use std::fs;

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

/// A 1x1 png, and the run of it that appears in a request that carries it.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn picture() -> Value {
    json!({"type": "image", "data": PNG, "mimeType": "image/png"})
}

fn words(text: &str) -> Value {
    json!({"type": "text", "text": text})
}

fn link(rig: &Rig, name: &str) -> Value {
    let uri = format!("file://{}", rig.folder.join(name).display());
    json!({"type": "resource_link", "uri": uri, "name": name})
}

fn buffer(rig: &Rig, name: &str, text: &str) -> Value {
    let uri = format!("file://{}", rig.folder.join(name).display());
    json!({"type": "resource", "resource": {"uri": uri, "text": text}})
}

fn context() -> Value {
    json!({"saya": {"context": [{"kind": "cell", "label": "Query 1", "text": "CONTEXT-MARKER"}]}})
}

fn png_file(rig: &Rig, name: &str) {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(PNG)
        .unwrap();
    fs::write(rig.folder.join(name), bytes).unwrap();
}

fn said(notes: &[Value]) -> String {
    notes
        .iter()
        .filter_map(|note| note["params"]["update"]["content"]["text"].as_str())
        .collect()
}

/// One prompt of `blocks` with context attached: the request and what the
/// client was told.
async fn sent(rig: Rig, blocks: impl Fn(&Rig) -> Vec<Value>) -> (String, String) {
    let (_, (notes, answer)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let params = json!({"sessionId": id, "prompt": blocks(&rig), "_meta": context()});
        let answer = client.call("session/prompt", params).await;
        (client.notes.clone(), answer)
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    (rig.provider.bodies()[0].clone(), said(&notes))
}

#[tokio::test]
async fn a_picture_rides_with_context() {
    let rig = Rig::new("att-ctx", vec![Reply::Text("ok")]);
    let (body, _) = sent(rig, |_| vec![words("what is it"), picture()]).await;
    assert!(body.contains("CONTEXT-MARKER"), "{body}");
    assert!(body.contains(PNG), "the picture is sent: {body}");
}

#[tokio::test]
async fn everything_attached_rides_together() {
    let rig = Rig::new("att-all", vec![Reply::Text("ok")]);
    png_file(&rig, "shot.png");
    fs::write(rig.folder.join("notes.txt"), "FILE-MARKER").unwrap();
    rig.write_config_skill("deploy", "SKILL-MARKER");
    let (body, _) = sent(rig, |rig| {
        vec![
            words("/deploy now"),
            picture(),
            link(rig, "shot.png"),
            link(rig, "notes.txt"),
            buffer(rig, "lib.rs", "BUFFER-MARKER"),
        ]
    })
    .await;
    for marker in [
        "CONTEXT-MARKER",
        "FILE-MARKER",
        "BUFFER-MARKER",
        "SKILL-MARKER",
    ] {
        assert!(body.contains(marker), "{marker}: {body}");
    }
    assert_eq!(body.matches(PNG).count(), 2, "both pictures: {body}");
}

#[tokio::test]
async fn a_picture_rides_a_user_command_and_a_later_turn_of_a_loaded_chat() {
    let rig = Rig::new("att-load", vec![Reply::Text("one"), Reply::Text("two")]);
    let commands = rig.folder.join(".saya/commands");
    fs::create_dir_all(&commands).unwrap();
    fs::write(commands.join("look.md"), "COMMAND-MARKER $ARGUMENTS").unwrap();
    let _ = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let first = json!({"sessionId": id, "prompt": [words("/look here"), picture()], "_meta": context()});
        client.call("session/prompt", first).await;
        client.call("session/close", json!({"sessionId": id})).await;
        let load = json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []});
        client.call("session/load", load).await;
        let second = json!({"sessionId": id, "prompt": [words("again"), picture()], "_meta": context()});
        client.call("session/prompt", second).await
    })
    .await;
    let bodies = rig.provider.bodies();
    assert!(
        bodies[0].contains("COMMAND-MARKER") && bodies[0].contains(PNG),
        "{}",
        bodies[0]
    );
    assert!(
        bodies[1].contains("again") && bodies[1].contains(PNG),
        "{}",
        bodies[1]
    );
}

#[tokio::test]
async fn what_is_left_out_is_said_to_the_client() {
    let rig = Rig::new("att-left", vec![Reply::Text("ok")]);
    fs::write(rig.folder.join("bad.png"), "not a picture").unwrap();
    fs::write(rig.folder.join("big.txt"), "x".repeat(70 * 1024)).unwrap();
    let (_, told) = sent(rig, |rig| {
        vec![
            words("look"),
            link(rig, "bad.png"),
            link(rig, "big.txt"),
            buffer(rig, ".env", "KEY=1"),
        ]
    })
    .await;
    for name in ["bad.png", "big.txt", ".env"] {
        assert!(told.contains(name), "{name} is named: {told}");
    }
}

#[tokio::test]
async fn a_linked_picture_that_is_not_there_refuses_the_prompt() {
    let rig = Rig::new("att-gone", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let params = json!({"sessionId": id, "prompt": [words("look"), link(&rig, "gone.png")]});
        client.call("session/prompt", params).await
    })
    .await;
    assert_eq!(answer["error"]["code"], -32602, "{answer}");
}
