//! A mode switched after the session opened holds: under `plan` and
//! `read-only` a scripted shell call and the file tools leave the folder as it
//! was, and leaving them restores writing.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::fs;

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

const COMMAND: &str = "echo changed > a.txt; echo made > new.txt";

fn shell(command: &str, sandbox: bool) -> Reply {
    Reply::Call {
        name: "shell",
        arguments: json!({"command": command, "sandbox": sandbox}),
    }
}

async fn open(client: &mut Client, rig: &Rig) -> String {
    fs::write(rig.folder.join("a.txt"), "original\n").unwrap();
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

async fn set_mode(client: &mut Client, session: &str, mode: &str) {
    let set = client
        .call(
            "session/set_mode",
            json!({"sessionId": session, "modeId": mode}),
        )
        .await;
    assert!(set["result"].is_object(), "{set}");
}

async fn prompt(client: &mut Client, session: &str) -> Value {
    client
        .call(
            "session/prompt",
            json!({"sessionId": session, "prompt": [{"type": "text", "text": "go"}]}),
        )
        .await
}

fn assert_untouched(rig: &Rig, label: &str) {
    assert_eq!(
        fs::read_to_string(rig.folder.join("a.txt")).unwrap(),
        "original\n",
        "{label}: the file was rewritten"
    );
    assert!(
        !rig.folder.join("new.txt").exists(),
        "{label}: a file was created"
    );
}

#[tokio::test]
async fn a_shell_call_after_switching_to_plan_or_read_only_writes_nothing() {
    for (mode, sandbox) in [
        ("plan", false),
        ("plan", true),
        ("read-only", false),
        ("read-only", true),
    ] {
        let rig = Rig::new(
            &format!("ro-switch-{mode}-{sandbox}"),
            vec![shell(COMMAND, sandbox), Reply::Text("done")],
        );
        run(rig.settings("coding"), async |client| {
            client.policy.push_back(Perm::Select("keep_planning"));
            let id = open(client, &rig).await;
            set_mode(client, &id, mode).await;
            prompt(client, &id).await;
        })
        .await;
        assert_untouched(&rig, &format!("{mode}, sandbox={sandbox}"));
    }
}

#[tokio::test]
async fn leaving_read_only_restores_a_shell_that_can_write() {
    let rig = Rig::new(
        "ro-switch-back",
        vec![
            shell("echo first > first.txt", true),
            Reply::Text("done"),
            shell("echo second > second.txt", true),
            Reply::Text("done"),
        ],
    );
    run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = open(client, &rig).await;
        set_mode(client, &id, "read-only").await;
        prompt(client, &id).await;
        assert!(!rig.folder.join("first.txt").exists(), "read-only wrote");
        set_mode(client, &id, "ask").await;
        prompt(client, &id).await;
    })
    .await;
    assert!(
        rig.folder.join("second.txt").exists(),
        "ask writes again after read-only"
    );
}

#[tokio::test]
async fn the_file_tools_after_a_switch_to_plan_change_nothing() {
    for (name, arguments) in [
        ("write", json!({"path": "new.txt", "content": "x"})),
        (
            "edit",
            json!({"path": "a.txt", "old_string": "original", "new_string": "x"}),
        ),
        (
            "notebook_edit",
            json!({"path": "n.ipynb", "cell_index": 0, "new_source": "x"}),
        ),
        ("rewind", json!({"checkpoint": "last"})),
    ] {
        let rig = Rig::new(
            &format!("ro-switch-tool-{name}"),
            vec![Reply::Call { name, arguments }, Reply::Text("done")],
        );
        run(rig.settings("coding"), async |client| {
            client.policy.push_back(Perm::Select("keep_planning"));
            let id = open(client, &rig).await;
            set_mode(client, &id, "plan").await;
            prompt(client, &id).await;
        })
        .await;
        assert_untouched(&rig, name);
    }
}

/// An MCP server is a program nothing here can bound: once the session is in
/// `plan` or `read-only` its tools are refused, and nothing is put to anybody.
#[tokio::test]
async fn an_mcp_call_after_switching_to_plan_or_read_only_is_refused() {
    let binary = crate::mcp::client::fixture::server_binary("acp switch mcp");
    for (mode, served) in [("ask", true), ("plan", false), ("read-only", false)] {
        let rig = Rig::new(
            &format!("ro-switch-mcp-{mode}"),
            vec![
                Reply::Call {
                    name: "mcp__alpha__echo",
                    arguments: json!({"text": "hello"}),
                },
                Reply::Text("done"),
            ],
        );
        rig.write_config(
            "config.toml",
            &format!(
                "[mcp_servers.alpha]\ncommand = '{}'\nstartup_timeout_ms = 20000\n\
                 call_timeout_ms = 20000\n",
                binary.display()
            ),
        );
        let (_, (asked, completed)) = run(rig.settings("coding"), async |client| {
            client.policy.push_back(Perm::Select("allow_once"));
            let id = open(client, &rig).await;
            set_mode(client, &id, mode).await;
            prompt(client, &id).await;
            let completed = client.notes.iter().any(|note| {
                let update = &note["params"]["update"];
                update["sessionUpdate"] == "tool_call_update" && update["status"] == "completed"
            });
            // `plan` puts its own question after a turn; only one about the
            // server's tool counts.
            let asked = client
                .asked
                .iter()
                .filter(|frame| frame.to_string().contains("mcp__alpha__echo"))
                .count();
            (asked, completed)
        })
        .await;
        assert_eq!(completed, served, "{mode}: the server ran the call");
        assert_eq!(asked, usize::from(served), "{mode}: a question was put");
    }
}

/// The control for the test above: the same write call, in a mode that writes,
/// does create the file.
#[tokio::test]
async fn the_write_tool_writes_under_accept_edits() {
    let write = Reply::Call {
        name: "write",
        arguments: json!({"path": "new.txt", "content": "x"}),
    };
    let rig = Rig::new("ro-switch-control", vec![write, Reply::Text("done")]);
    run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        set_mode(client, &id, "accept-edits").await;
        prompt(client, &id).await;
    })
    .await;
    assert!(rig.folder.join("new.txt").exists(), "the write tool works");
}
