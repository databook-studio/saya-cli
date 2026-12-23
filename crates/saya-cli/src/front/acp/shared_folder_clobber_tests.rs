//! Two chats writing one folder must not silently overwrite each other: an edit
//! or a whole write over a file the other chat changed is refused until it is
//! read again, and a rewind of one chat leaves the other's file alone.

use std::fs;

use serde_json::{Value, json};

use super::fixture::Rig;
use super::shared_folder_fixture::*;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

fn read() -> Reply {
    Reply::Call {
        name: "read",
        arguments: json!({"path": "f.txt"}),
    }
}

fn edit(old: &'static str, new: &'static str) -> Reply {
    Reply::Call {
        name: "edit",
        arguments: json!({"path": "f.txt", "old_string": old, "new_string": new}),
    }
}

fn allow(client: &mut Client, times: usize) {
    for _ in 0..times {
        client.policy.push_back(Perm::Select("allow_once"));
    }
}

fn file(rig: &Rig) -> String {
    fs::read_to_string(rig.folder.join("f.txt")).expect("the file reads")
}

async fn two_chats(client: &mut Client, rig: &Rig) -> (String, String) {
    client.initialize().await;
    let first = id_of(&new_chat(client, rig).await);
    let second = id_of(&new_chat(client, rig).await);
    (first, second)
}

async fn ask(client: &mut Client, id: &str) -> Value {
    client.call("session/prompt", say(id, "go")).await
}

/// The first chat reads, the second changes `keep`, and the first then edits:
/// its edit is the one scripted here.
fn edit_after_the_other_chat(a_old: &'static str) -> Vec<Reply> {
    vec![
        read(),
        Reply::Text("read"),
        read(),
        edit("keep", "from b"),
        Reply::Text("b done"),
        edit(a_old, "from a"),
        Reply::Text("a done"),
    ]
}

/// Runs the three prompts over `f.txt`, and returns the file and the request
/// that carried the first chat's edit result back to the model.
async fn run_edit_after_the_other_chat(label: &str, a_old: &'static str) -> (String, String) {
    let rig = Rig::new(label, edit_after_the_other_chat(a_old));
    fs::write(rig.folder.join("f.txt"), "alpha\nkeep\n").unwrap();
    run(rig.settings("coding"), async |client| {
        allow(client, 2);
        let (a, b) = two_chats(client, &rig).await;
        ask(client, &a).await;
        ask(client, &b).await;
        assert_eq!(
            file(&rig),
            "alpha\nfrom b\n",
            "the second chat's edit lands"
        );
        ask(client, &a).await;
    })
    .await;
    (file(&rig), rig.provider.bodies().pop().unwrap())
}

#[tokio::test]
async fn an_edit_of_the_text_the_other_chat_changed_is_refused() {
    let (file, answered) = run_edit_after_the_other_chat("clobber-edit", "keep").await;
    assert_eq!(file, "alpha\nfrom b\n", "the stale edit must not land");
    assert!(answered.contains("changed"), "{answered}");
}

/// The existing rule for a file that moved under the model: an edit whose
/// anchor still matches exactly once applies to the current content, so the
/// other chat's change stays, and the model is told the file had changed.
#[tokio::test]
async fn an_edit_elsewhere_in_that_file_keeps_the_other_change_and_says_so() {
    let (file, answered) = run_edit_after_the_other_chat("clobber-merge", "alpha").await;
    assert_eq!(file, "from a\nfrom b\n");
    assert!(
        answered.contains("the file changed since you read it"),
        "{answered}"
    );
}

#[tokio::test]
async fn a_whole_write_over_a_file_the_other_chat_changed_is_refused() {
    let rig = Rig::new(
        "clobber-write",
        vec![
            read(),
            Reply::Text("read"),
            read(),
            edit("keep", "from b"),
            Reply::Text("b done"),
            Reply::Write {
                path: "f.txt",
                content: "from a\n",
            },
            Reply::Text("a done"),
        ],
    );
    fs::write(rig.folder.join("f.txt"), "alpha\nkeep\n").unwrap();
    run(rig.settings("coding"), async |client| {
        allow(client, 2);
        let (a, b) = two_chats(client, &rig).await;
        ask(client, &a).await;
        ask(client, &b).await;
        ask(client, &a).await;
    })
    .await;
    assert_eq!(file(&rig), "alpha\nfrom b\n");
}

#[tokio::test]
async fn a_rewind_leaves_the_file_the_other_chat_changed() {
    let rig = Rig::new(
        "clobber-rewind",
        vec![
            Reply::Write {
                path: "f.txt",
                content: "a one\n",
            },
            Reply::Text("one"),
            Reply::Write {
                path: "f.txt",
                content: "a two\n",
            },
            Reply::Text("two"),
            read(),
            edit("a two", "from b"),
            Reply::Text("b done"),
        ],
    );
    run(rig.settings("coding"), async |client| {
        allow(client, 3);
        let (a, b) = two_chats(client, &rig).await;
        let first = ask(client, &a).await["result"]["_meta"]["saya"]["messageId"].clone();
        ask(client, &a).await;
        ask(client, &b).await;
        let undone = client
            .call(
                "_saya/rewind",
                json!({"sessionId": a, "messageId": first, "scope": "files", "dryRun": false}),
            )
            .await;
        assert_eq!(undone["result"]["skipped"], json!(["f.txt"]), "{undone}");
    })
    .await;
    assert_eq!(
        file(&rig),
        "from b\n",
        "the rewind overwrote the other chat"
    );
}

/// Another writer changes the file while the chat's turn is still running, so
/// the turn's own checkpoint reads bytes the chat never wrote.
#[tokio::test]
async fn a_rewind_leaves_a_change_made_while_its_turn_ran() {
    let rig = Rig::new(
        "clobber-midturn",
        vec![
            Reply::Write {
                path: "f.txt",
                content: "a one\n",
            },
            Reply::Text("one"),
            Reply::Write {
                path: "f.txt",
                content: "a two\n",
            },
            Reply::Text("two"),
        ],
    );
    rig.provider.hold_request(3);
    run(rig.settings("coding"), async |client| {
        allow(client, 2);
        client.initialize().await;
        let a = id_of(&new_chat(client, &rig).await);
        let first = ask(client, &a).await["result"]["_meta"]["saya"]["messageId"].clone();
        let running = client.begin("session/prompt", say(&a, "go")).await;
        // The second write's permission is answered, then its turn waits on
        // the held request.
        while client.asked.len() < 2 {
            client.pump().await;
        }
        while rig.provider.arrived() < 4 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        fs::write(rig.folder.join("f.txt"), "from elsewhere\n").unwrap();
        rig.provider.release();
        client.finish(running).await;
        let undone = client
            .call(
                "_saya/rewind",
                json!({"sessionId": a, "messageId": first, "scope": "files", "dryRun": false}),
            )
            .await;
        assert_eq!(undone["result"]["skipped"], json!(["f.txt"]), "{undone}");
    })
    .await;
    assert_eq!(file(&rig), "from elsewhere\n");
}
