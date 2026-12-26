//! A write that cannot be made is refused before the person is asked about it,
//! and one that can be is asked about as ever.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

const BEFORE: &str = "alpha\nbeta\n";

fn call(name: &'static str, arguments: Value) -> Reply {
    Reply::Call { name, arguments }
}

/// Runs one turn in a folder that holds `notes.txt` and `terms.docx`, allowing
/// everything. Answers how often the person was asked, and the last request.
async fn turn(label: &str, mut script: Vec<Reply>) -> (usize, String, String) {
    script.push(Reply::Text("done"));
    let rig = Rig::new(label, script);
    let notes = rig.folder.join("notes.txt");
    std::fs::write(&notes, BEFORE).unwrap();
    std::fs::write(rig.folder.join("terms.docx"), "theirs").unwrap();
    let (_, asked) = run(rig.settings("coding"), async |client| {
        client
            .policy
            .extend([const { Perm::Select("allow_once") }; 4]);
        client.initialize().await;
        let params = json!({"cwd": rig.folder, "mcpServers": []});
        let id = client.call("session/new", params).await["result"]["sessionId"].clone();
        let text = "change my notes, and write our terms as a Word document";
        let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": text}]});
        client.call("session/prompt", prompt).await;
        client.asked.len()
    })
    .await;
    assert_eq!(
        std::fs::read_to_string(rig.folder.join("terms.docx")).unwrap(),
        "theirs"
    );
    let last = rig.provider.bodies().last().unwrap().clone();
    (asked, last, std::fs::read_to_string(notes).unwrap())
}

fn edit() -> Value {
    json!({"path": "notes.txt", "old_text": "beta", "new_text": "gamma"})
}

#[tokio::test]
async fn nobody_is_asked_about_a_write_to_a_file_that_was_not_read() {
    let cases = [
        ("edit", edit(), "workspace edit refused"),
        (
            "edit",
            json!({"path": "notes.txt", "offset": 11, "chunk": "more"}),
            "workspace append refused",
        ),
        (
            "edit",
            json!({"path": "notes.txt", "edits": [{"old_text": "beta", "new_text": "gamma"}]}),
            "workspace edit refused",
        ),
        (
            "write",
            json!({"path": "notes.txt", "content": "mine"}),
            "workspace write refused",
        ),
    ];
    for (at, (name, arguments, words)) in cases.into_iter().enumerate() {
        let (asked, told, after) = turn(&format!("unread-{at}"), vec![call(name, arguments)]).await;
        assert_eq!(asked, 0, "{name} {at}");
        assert!(told.contains(words), "{name} {at}: {told}");
        let why = "this file exists and was not changed; pass expected_digest from a fresh read";
        assert!(told.contains(why), "{name} {at}: {told}");
        assert_eq!(after, BEFORE, "{name} {at}");
    }
}

#[tokio::test]
async fn nobody_is_asked_about_a_document_whose_name_is_taken() {
    let arguments = json!({"path": "terms.docx", "content": "# Terms"});
    let (asked, told, _) = turn("taken", vec![call("create_document", arguments)]).await;
    assert_eq!(asked, 0);
    assert!(told.contains("a file of this name exists"), "{told}");
}

#[tokio::test]
async fn after_a_read_the_same_edit_is_asked_about_and_made() {
    let read = call("read", json!({"path": "notes.txt"}));
    let script = vec![call("edit", edit()), read, call("edit", edit())];
    let (asked, _, after) = turn("read-then-edit", script).await;
    assert_eq!(asked, 1);
    assert_eq!(after, "alpha\ngamma\n");
}

/// A file the tools keep private is not told of unasked: its size and digest
/// stay behind the person's answer, as before.
#[tokio::test]
async fn a_private_file_is_still_asked_about_first() {
    let arguments = json!({"path": ".env", "content": "A=2"});
    let rig = Rig::new(
        "unread-private",
        vec![call("write", arguments), Reply::Text("ok")],
    );
    std::fs::write(rig.folder.join(".env"), "A=1").unwrap();
    run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("reject_once"));
        client.initialize().await;
        let params = json!({"cwd": rig.folder, "mcpServers": []});
        let id = client.call("session/new", params).await["result"]["sessionId"].clone();
        let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
        client.call("session/prompt", prompt).await;
        assert_eq!(client.asked.len(), 1);
    })
    .await;
    assert!(!rig.provider.bodies()[1].contains("current_digest"));
}
