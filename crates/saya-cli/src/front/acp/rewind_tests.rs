//! `_saya/rewind`: the conversation cut back to a message, the files put back
//! through the run's own checkpoints, or both; a dry run changes nothing.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn say(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

async fn ask(client: &mut Client, session: &str, text: &str) -> String {
    let answer = client.call("session/prompt", say(session, text)).await;
    answer["result"]["_meta"]["saya"]["messageId"]
        .as_str()
        .unwrap_or_else(|| panic!("no message id: {answer}"))
        .to_owned()
}

async fn rewind(
    client: &mut Client,
    session: &str,
    message: &str,
    scope: &str,
    dry: bool,
) -> Value {
    let params = json!({
        "sessionId": session, "messageId": message, "scope": scope, "dryRun": dry
    });
    client.call("_saya/rewind", params).await
}

fn writes() -> Vec<Reply> {
    vec![
        Reply::Write {
            path: "out.txt",
            content: "one",
        },
        Reply::Text("wrote one"),
        Reply::Write {
            path: "out.txt",
            content: "two",
        },
        Reply::Text("wrote two"),
        Reply::Text("after the rewind"),
    ]
}

fn allow_twice(client: &mut Client) {
    client.policy.push_back(Perm::Select("allow_once"));
    client.policy.push_back(Perm::Select("allow_once"));
}

#[tokio::test]
async fn the_conversation_is_cut_back_to_the_message() {
    let rig = Rig::new("rw-conv", writes());
    let (_, (result, after)) = run(rig.settings("coding"), async |client| {
        allow_twice(client);
        let id = open(client, &rig).await;
        let first = ask(client, &id, "make it one").await;
        ask(client, &id, "make it two").await;
        let result = rewind(client, &id, &first, "conversation", false).await;
        client.call("session/prompt", say(&id, "and now")).await;
        (result, rig.provider.bodies())
    })
    .await;
    assert_eq!(result["result"]["turnsRemoved"], 1, "{result}");
    assert_eq!(result["result"]["dryRun"], false);
    let last = after.last().unwrap();
    assert!(last.contains("make it one"), "{last}");
    assert!(!last.contains("make it two"), "{last}");
    assert_eq!(
        std::fs::read_to_string(rig.folder.join("out.txt")).unwrap(),
        "two",
        "the conversation scope leaves the files alone"
    );
}

#[tokio::test]
async fn files_are_restored_through_the_checkpoints_and_a_dry_run_changes_nothing() {
    let rig = Rig::new("rw-files", writes());
    let (_, (dry, real)) = run(rig.settings("coding"), async |client| {
        allow_twice(client);
        let id = open(client, &rig).await;
        let first = ask(client, &id, "make it one").await;
        ask(client, &id, "make it two").await;
        let dry = rewind(client, &id, &first, "files", true).await;
        assert_eq!(
            std::fs::read_to_string(rig.folder.join("out.txt")).unwrap(),
            "two",
            "a dry run writes nothing"
        );
        let real = rewind(client, &id, &first, "files", false).await;
        (dry, real)
    })
    .await;
    assert_eq!(dry["result"]["dryRun"], true, "{dry}");
    assert_eq!(dry["result"]["files"], json!(["out.txt"]), "{dry}");
    assert_eq!(real["result"]["files"], json!(["out.txt"]), "{real}");
    assert_eq!(real["result"]["turnsRemoved"], 0, "{real}");
    assert_eq!(
        std::fs::read_to_string(rig.folder.join("out.txt")).unwrap(),
        "one"
    );
}

#[tokio::test]
async fn both_cuts_the_conversation_and_restores_the_files() {
    let rig = Rig::new("rw-both", writes());
    let (_, result) = run(rig.settings("coding"), async |client| {
        allow_twice(client);
        let id = open(client, &rig).await;
        let first = ask(client, &id, "make it one").await;
        ask(client, &id, "make it two").await;
        rewind(client, &id, &first, "both", false).await
    })
    .await;
    assert_eq!(result["result"]["turnsRemoved"], 1, "{result}");
    assert_eq!(result["result"]["files"], json!(["out.txt"]), "{result}");
    assert_eq!(
        std::fs::read_to_string(rig.folder.join("out.txt")).unwrap(),
        "one"
    );
}

#[tokio::test]
async fn a_dry_run_of_the_conversation_counts_without_cutting() {
    let rig = Rig::new("rw-dry-conv", writes());
    let (_, (dry, bodies)) = run(rig.settings("coding"), async |client| {
        allow_twice(client);
        let id = open(client, &rig).await;
        let first = ask(client, &id, "make it one").await;
        ask(client, &id, "make it two").await;
        let dry = rewind(client, &id, &first, "conversation", true).await;
        client.call("session/prompt", say(&id, "and now")).await;
        (dry, rig.provider.bodies())
    })
    .await;
    assert_eq!(dry["result"]["turnsRemoved"], 1, "{dry}");
    assert!(bodies.last().unwrap().contains("make it two"));
}

#[tokio::test]
async fn bad_requests_are_refused() {
    let rig = Rig::new("rw-bad", writes());
    let (_, answers) = run(rig.settings("coding"), async |client| {
        allow_twice(client);
        let id = open(client, &rig).await;
        let first = ask(client, &id, "make it one").await;
        let mut answers = Vec::new();
        for params in [
            json!({"sessionId": id, "messageId": first, "scope": "sideways", "dryRun": false}),
            json!({"sessionId": id, "messageId": "msg-9", "scope": "both", "dryRun": false}),
            json!({"sessionId": id, "scope": "both"}),
            json!({"sessionId": id, "messageId": first}),
            json!({"sessionId": "ghost", "messageId": first, "scope": "both"}),
        ] {
            answers.push(client.call("_saya/rewind", params).await);
        }
        answers
    })
    .await;
    let codes: Vec<i64> = answers
        .iter()
        .map(|a| a["error"]["code"].as_i64().unwrap_or_default())
        .collect();
    assert_eq!(
        codes,
        [-32602, -32602, -32602, -32602, -32002],
        "{answers:?}"
    );
}

#[tokio::test]
async fn a_rewind_is_refused_while_the_session_is_busy() {
    let rig = Rig::new("rw-busy", writes());
    rig.provider.hold_first();
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .send(
                json!({"jsonrpc":"2.0","id":81,"method":"session/prompt","params":say(&id, "go")}),
            )
            .await;
        while rig.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let answer = rewind(client, &id, "msg-1", "both", false).await;
        rig.provider.release();
        client.answer().await;
        answer
    })
    .await;
    assert_eq!(answer["error"]["code"], -32001, "{answer}");
}

/// A repository that names programs for `git` to run, and a written file that
/// has since become a link out of the folder.
#[cfg(unix)]
#[tokio::test]
async fn rewinding_in_a_hostile_folder_runs_nothing_and_stays_inside_it() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let rig = Rig::new("rw-hostile", writes());
    let outside = rig.folder.with_file_name("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let marker = outside.join("ran");
    let program = outside.join("program.sh");
    let script = format!("#!/bin/sh\necho ran >> '{}'\ncat\n", marker.display());
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .args(args)
            .current_dir(&rig.folder)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    std::fs::write(rig.folder.join(".gitattributes"), "*.txt filter=x diff=x\n").unwrap();
    for key in [
        "core.fsmonitor",
        "filter.x.clean",
        "filter.x.smudge",
        "diff.x.textconv",
    ] {
        git(&["config", key, program.to_str().unwrap()]);
    }
    let hook = rig.folder.join(".git/hooks/post-index-change");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::copy(&program, hook).unwrap();
    let victim = outside.join("profile");
    std::fs::write(&victim, "original\n").unwrap();
    let (_, real) = run(rig.settings("coding"), async |client| {
        allow_twice(client);
        let id = open(client, &rig).await;
        let first = ask(client, &id, "make it one").await;
        ask(client, &id, "make it two").await;
        std::fs::remove_file(rig.folder.join("out.txt")).unwrap();
        symlink(&victim, rig.folder.join("out.txt")).unwrap();
        rewind(client, &id, &first, "files", false).await
    })
    .await;
    assert_eq!(
        std::fs::read_to_string(&victim).unwrap(),
        "original\n",
        "{real}"
    );
    assert!(
        !marker.exists(),
        "a program the repository names ran: {real}"
    );
}
