//! `_saya/rewind` names messages: the files go back to what stood at the end of
//! one, whatever the messages between changed or did not change. Every case
//! reads the file from disk, and a dry run names what the real run does.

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

async fn ask(client: &mut Client, session: &str, text: &str) {
    let params = json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]});
    client.call("session/prompt", params).await;
}

async fn rewind(client: &mut Client, session: &str, n: usize, scope: &str, dry: bool) -> Value {
    let params = json!({
        "sessionId": session, "messageId": format!("msg-{n}"), "scope": scope, "dryRun": dry
    });
    client.call("_saya/rewind", params).await["result"].clone()
}

/// A dry run, then the real one: the same files named by both.
async fn both_runs(client: &mut Client, session: &str, n: usize, scope: &str) -> Value {
    let dry = rewind(client, session, n, scope, true).await;
    let real = rewind(client, session, n, scope, false).await;
    assert_eq!(dry["files"], real["files"], "dry {dry} real {real}");
    real
}

fn write(path: &'static str, content: &'static str) -> Reply {
    Reply::Write { path, content }
}

/// A file the folder already holds is read before it can be written.
fn read(path: &'static str) -> Reply {
    Reply::Call {
        name: "read",
        arguments: json!({"path": path}),
    }
}

fn file(rig: &Rig, name: &str) -> Option<String> {
    std::fs::read_to_string(rig.folder.join(name)).ok()
}

fn files(result: &Value) -> Value {
    result["files"].clone()
}

#[tokio::test]
async fn a_plain_message_then_an_edit_rewound_to_the_plain_one() {
    let script = vec![
        Reply::Text("an answer"),
        read("cart.py"),
        write("cart.py", "edited\n"),
        Reply::Text("edited it"),
    ];
    let rig = Rig::new("rwf-plain-edit", script);
    std::fs::write(rig.folder.join("cart.py"), "original\n").unwrap();
    let (_, result) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        ask(client, &id, "a question").await;
        ask(client, &id, "edit the cart").await;
        assert_eq!(file(&rig, "cart.py").as_deref(), Some("edited\n"));
        both_runs(client, &id, 1, "both").await
    })
    .await;
    assert_eq!(files(&result), json!(["cart.py"]), "{result}");
    assert_eq!(result["turnsRemoved"], 1);
    assert_eq!(result["commandsRan"], false);
    assert_eq!(file(&rig, "cart.py").as_deref(), Some("original\n"));
}

#[tokio::test]
async fn an_edit_a_plain_message_and_an_edit() {
    for (message, expected) in [(2, "one"), (1, "one")] {
        let script = vec![
            write("out.txt", "one"),
            Reply::Text("wrote one"),
            Reply::Text("an answer"),
            write("out.txt", "three"),
            Reply::Text("wrote three"),
        ];
        let rig = Rig::new(&format!("rwf-gap-{message}"), script);
        let (_, result) = run(rig.settings("coding"), async |client| {
            let id = open(client, &rig).await;
            ask(client, &id, "make it one").await;
            ask(client, &id, "a question").await;
            ask(client, &id, "make it three").await;
            both_runs(client, &id, message, "files").await
        })
        .await;
        assert_eq!(files(&result), json!(["out.txt"]), "{result}");
        assert_eq!(file(&rig, "out.txt").as_deref(), Some(expected));
    }
}

#[tokio::test]
async fn before_the_first_message_is_the_folder_as_it_was() {
    let script = vec![
        read("cart.py"),
        write("cart.py", "edited\n"),
        Reply::Text("edited it"),
        write("new.txt", "new"),
        Reply::Text("made it"),
    ];
    let rig = Rig::new("rwf-baseline", script);
    std::fs::write(rig.folder.join("cart.py"), "original\n").unwrap();
    let (_, result) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        ask(client, &id, "edit the cart").await;
        ask(client, &id, "make a file").await;
        both_runs(client, &id, 0, "both").await
    })
    .await;
    assert_eq!(files(&result), json!(["cart.py", "new.txt"]), "{result}");
    assert_eq!(result["turnsRemoved"], 2);
    assert_eq!(file(&rig, "cart.py").as_deref(), Some("original\n"));
    assert_eq!(file(&rig, "new.txt"), None);
}

#[tokio::test]
async fn a_rewind_still_works_after_load() {
    let script = vec![
        write("out.txt", "one"),
        Reply::Text("wrote one"),
        Reply::Text("an answer"),
        write("out.txt", "three"),
        Reply::Text("wrote three"),
    ];
    let rig = Rig::new("rwf-load", script);
    let (_, id) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        ask(client, &id, "make it one").await;
        ask(client, &id, "a question").await;
        ask(client, &id, "make it three").await;
        id
    })
    .await;
    let (_, result) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let params = json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []});
        client.call("session/load", params).await;
        both_runs(client, &id, 2, "both").await
    })
    .await;
    assert_eq!(files(&result), json!(["out.txt"]), "{result}");
    assert_eq!(file(&rig, "out.txt").as_deref(), Some("one"));
}

#[tokio::test]
async fn message_numbers_used_again_after_a_rewind_name_the_new_messages() {
    let script = vec![
        write("out.txt", "one"),
        Reply::Text("wrote one"),
        write("out.txt", "two"),
        Reply::Text("wrote two"),
        write("out.txt", "three"),
        Reply::Text("wrote three"),
        Reply::Text("an answer"),
        read("out.txt"),
        write("out.txt", "again"),
        Reply::Text("wrote again"),
    ];
    let rig = Rig::new("rwf-reuse", script);
    let (_, result) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        for text in ["make it one", "make it two", "make it three"] {
            ask(client, &id, text).await;
        }
        both_runs(client, &id, 1, "both").await;
        assert_eq!(file(&rig, "out.txt").as_deref(), Some("one"));
        ask(client, &id, "a question").await;
        ask(client, &id, "write again").await;
        assert_eq!(file(&rig, "out.txt").as_deref(), Some("again"));
        both_runs(client, &id, 2, "files").await
    })
    .await;
    assert_eq!(files(&result), json!(["out.txt"]), "{result}");
    assert_eq!(file(&rig, "out.txt").as_deref(), Some("one"));
}

#[tokio::test]
async fn a_conversation_only_cut_keeps_the_files_in_step() {
    let script = vec![
        write("out.txt", "one"),
        Reply::Text("wrote one"),
        write("out.txt", "two"),
        Reply::Text("wrote two"),
        Reply::Text("an answer"),
    ];
    let rig = Rig::new("rwf-conv-cut", script);
    let (_, (kept, back)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        ask(client, &id, "make it one").await;
        ask(client, &id, "make it two").await;
        rewind(client, &id, 1, "conversation", false).await;
        ask(client, &id, "a question").await;
        // The file still holds what the dropped message wrote.
        let kept = both_runs(client, &id, 2, "files").await;
        let back = both_runs(client, &id, 1, "files").await;
        (kept, back)
    })
    .await;
    assert_eq!(files(&kept), json!([]), "{kept}");
    assert_eq!(files(&back), json!(["out.txt"]), "{back}");
    assert_eq!(file(&rig, "out.txt").as_deref(), Some("one"));
}

#[tokio::test]
async fn a_file_put_back_by_the_agent_can_still_be_rewound() {
    let script = vec![
        read("cart.py"),
        write("cart.py", "edited\n"),
        Reply::Text("edited it"),
        read("cart.py"),
        write("cart.py", "original\n"),
        Reply::Text("put it back"),
    ];
    let rig = Rig::new("rwf-reverted", script);
    std::fs::write(rig.folder.join("cart.py"), "original\n").unwrap();
    let (_, result) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        ask(client, &id, "edit the cart").await;
        ask(client, &id, "put it back").await;
        both_runs(client, &id, 1, "files").await
    })
    .await;
    assert_eq!(files(&result), json!(["cart.py"]), "{result}");
    assert_eq!(file(&rig, "cart.py").as_deref(), Some("edited\n"));
}

#[tokio::test]
async fn a_file_changed_by_someone_else_is_skipped_by_both_runs() {
    let script = vec![
        write("out.txt", "one"),
        Reply::Text("wrote one"),
        write("out.txt", "two"),
        Reply::Text("wrote two"),
    ];
    let rig = Rig::new("rwf-foreign", script);
    let (_, (dry, real)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        ask(client, &id, "make it one").await;
        ask(client, &id, "make it two").await;
        std::fs::write(rig.folder.join("out.txt"), "mine").unwrap();
        let dry = rewind(client, &id, 1, "files", true).await;
        let real = rewind(client, &id, 1, "files", false).await;
        (dry, real)
    })
    .await;
    assert_eq!(dry["files"], json!([]), "{dry}");
    assert_eq!(dry["skipped"], json!(["out.txt"]), "{dry}");
    assert_eq!(real["files"], json!([]), "{real}");
    assert_eq!(real["skipped"], json!(["out.txt"]), "{real}");
    assert_eq!(file(&rig, "out.txt").as_deref(), Some("mine"));
}

#[tokio::test]
async fn a_command_in_a_dropped_message_is_said() {
    let script = vec![
        Reply::Text("an answer"),
        Reply::Call {
            name: "shell",
            arguments: json!({"command": "true"}),
        },
        Reply::Text("ran it"),
    ];
    let rig = Rig::new("rwf-command", script);
    let (_, (after, at)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        ask(client, &id, "a question").await;
        ask(client, &id, "run it").await;
        let after = rewind(client, &id, 1, "both", true).await;
        let at = rewind(client, &id, 2, "both", true).await;
        (after, at)
    })
    .await;
    assert_eq!(after["commandsRan"], true, "{after}");
    assert_eq!(at["commandsRan"], false, "{at}");
}
