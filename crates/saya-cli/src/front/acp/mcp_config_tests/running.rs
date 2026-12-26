//! `_saya/mcp/test` against small shell servers that behave badly, and what an
//! open chat does when the servers change.

use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;

/// A server that answers the handshake and lists one tool, whose description
/// repeats the value it was handed.
pub(super) const ANSWERS: &str = r#"read line
echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{}}}'
read line
read line
echo '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"t","description":"got '"$TOKEN"' \u202e","inputSchema":{"type":"object"}}]}}'
sleep 300
"#;

/// An executable script that first leaves a child of its own behind and
/// records both pids.
pub(super) fn script(rig: &Rig, name: &str, body: &str) -> String {
    let pids = pids_file(rig);
    let prelude = format!(
        "sleep 300 >/dev/null 2>&1 &\necho \"$$ $!\" > '{}'\n",
        pids.display()
    );
    executable(rig, name, &format!("{prelude}{body}"))
}

fn executable(rig: &Rig, name: &str, body: &str) -> String {
    let path = rig.root.join(name);
    let text = format!("#!/bin/sh\n{body}");
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_string_lossy().into_owned()
}

fn pids_file(rig: &Rig) -> std::path::PathBuf {
    rig.root.join("pids")
}

pub(super) fn pids(rig: &Rig) -> Vec<i32> {
    std::fs::read_to_string(pids_file(rig))
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|pid| pid.parse().ok())
        .collect()
}

/// Whether `pid` still runs. A dead one nobody has reaped yet does not.
fn runs(pid: i32) -> bool {
    // SAFETY: signal 0 only asks whether the process exists.
    if unsafe { libc::kill(pid, 0) } != 0 {
        return false;
    }
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let state = stat.rsplit(')').next().unwrap_or_default().trim_start();
    !state.starts_with('Z')
}

/// Waits for every process the script started to be gone. It blocks on purpose:
/// what ends them must not need the engine, which shares this thread, to go on
/// after its answer.
pub(super) fn assert_all_gone(rig: &Rig) {
    let started = pids(rig);
    assert_eq!(started.len(), 2, "the script did not start");
    let until = Instant::now() + Duration::from_secs(10);
    while started.iter().any(|pid| runs(*pid)) {
        assert!(Instant::now() < until, "left running: {started:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub(super) fn saved(rig: &Rig, command: &str, extra: &str) {
    rig.write_config(
        "config.toml",
        &format!(
            "[mcp_servers.a]\ncommand = '{command}'\n\
             env = {{ TOKEN = {{ keyring = \"mcp.a.token\" }} }}\n{extra}"
        ),
    );
}

/// Lists, then tests the saved server `a` with the digest the list gave.
pub(super) async fn test_saved(rig: &Rig) -> Value {
    let keys = keys();
    let (_, answer) = run(real(rig, &[], &keys), async |client: &mut Client| {
        let listed = client.call(LIST, json!({})).await;
        assert_eq!(pids(rig), Vec::<i32>::new(), "a listing started a server");
        let digest = listed["result"]["servers"][0]["digest"].clone();
        client
            .call(TEST, json!({"name": "a", "digest": digest}))
            .await
    })
    .await;
    assert!(!answer.to_string().contains(KEY), "{answer}");
    answer["result"].clone()
}

#[tokio::test]
async fn a_test_lists_the_tools_and_stops_everything_it_started() {
    let rig = Rig::new("mcp-test-ok", vec![]);
    saved(&rig, &script(&rig, "ok.sh", ANSWERS), "");
    let result = test_saved(&rig).await;
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["tools"][0]["name"], "t");
    assert_eq!(result["tools"][0]["description"], "got [redacted] \u{fffd}");
    assert_all_gone(&rig);
}

#[tokio::test]
async fn a_planned_server_is_tested_before_it_is_saved() {
    let rig = Rig::new("mcp-test-plan", vec![]);
    let command = script(&rig, "ok.sh", ANSWERS);
    let got = ask(
        &rig,
        vec![
            plan(json!([{"name": "a", "command": command,
                         "env": {"TOKEN": {"keyring": "mcp.a.token"}}}])),
            (TEST, json!({"planId": "$", "name": "a"})),
        ],
    )
    .await;
    assert_eq!(got[1]["result"]["ok"], true, "{}", got[1]);
    assert_eq!(config(&rig), "", "a test saved something");
    assert_all_gone(&rig);
}

#[tokio::test]
async fn a_server_that_is_silent_floods_or_quotes_its_key_fails_and_is_stopped() {
    let cases = [
        ("silent", "sleep 300\n"),
        (
            "flood",
            "while :; do echo '{\"jsonrpc\":\"2.0\",\"method\":\"x\"}'; done\n",
        ),
        (
            "huge",
            "head -c 6000000 /dev/zero | tr '\\0' a\necho\nsleep 300\n",
        ),
        (
            "echo",
            "echo \"$TOKEN\" >&2\nread line\necho \"{\\\"jsonrpc\\\":\\\"2.0\\\",\\\"id\\\":1,\\\"error\\\":{\\\"code\\\":1,\\\"message\\\":\\\"$TOKEN\\\"}}\"\nsleep 300\n",
        ),
        ("quits", "exit 3\n"),
    ];
    for (name, body) in cases {
        let rig = Rig::new(&format!("mcp-test-{name}"), vec![]);
        saved(
            &rig,
            &script(&rig, name, body),
            "startup_timeout_ms = 10000\n",
        );
        let result = test_saved(&rig).await;
        assert_eq!(result["ok"], false, "{name}: {result}");
        assert!(
            result["error"].as_str().unwrap().len() < 600,
            "{name}: {result}"
        );
        assert_all_gone(&rig);
    }
}

#[tokio::test]
async fn a_closed_connection_stops_the_test_and_one_runs_at_a_time() {
    let rig = Rig::new("mcp-test-closed", vec![]);
    saved(
        &rig,
        &script(&rig, "hang.sh", "sleep 300\n"),
        "startup_timeout_ms = 30000\n",
    );
    let keys = keys();
    let started = Instant::now();
    run(real(&rig, &[], &keys), async |client: &mut Client| {
        let listed = client.call(LIST, json!({})).await;
        let digest = listed["result"]["servers"][0]["digest"].clone();
        let stale = client
            .call(TEST, json!({"name": "a", "digest": "old"}))
            .await;
        assert_eq!(code(&stale), -32002, "{stale}");
        assert_eq!(
            pids(&rig),
            Vec::<i32>::new(),
            "a stale test started the server"
        );
        client
            .begin(TEST, json!({"name": "a", "digest": digest}))
            .await;
        let busy = client
            .call(TEST, json!({"name": "a", "digest": digest}))
            .await;
        assert_eq!(code(&busy), -32001, "{busy}");
        while pids(&rig).len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "the close waited"
    );
    assert_all_gone(&rig);
}

#[tokio::test]
async fn the_time_limit_holds_whatever_the_entry_allows() {
    let rig = Rig::new("mcp-test-limit", vec![]);
    let command = script(&rig, "hang.sh", "sleep 300\n");
    saved(&rig, &command, "startup_timeout_ms = 30000\n");
    let settings = real(&rig, &[], &keys());
    let runtime = (settings.runtime)(&rig.folder).unwrap();
    let server = runtime.resolved.mcp_servers.servers[0].clone();
    let resolver = saya_config::MapSecretResolver::new(std::collections::BTreeMap::new())
        .with_key_store(Arc::clone(&settings.keys));
    let ran = crate::mcp::client::test(
        server,
        Box::new(resolver),
        Arc::default(),
        Duration::from_secs(10),
    )
    .await;
    let why = ran.err().expect("the server never answers");
    assert!(
        why.words
            .contains("did not answer within 10 s; its first start may"),
        "{why:?}"
    );
    assert_all_gone(&rig);
}

#[tokio::test]
async fn an_open_chat_keeps_the_servers_it_opened_with() {
    let rig = Rig::new("mcp-open-chat", vec![]);
    // No stored key: a chat reads the machine's own key store.
    // Nor a child of its own: a chat stops the server's own process only.
    let command = executable(&rig, "ok.sh", ANSWERS.strip_suffix("sleep 300\n").unwrap());
    rig.write_config(
        "config.toml",
        &format!("[mcp_servers.a]\ncommand = '{command}'\nstartup_timeout_ms = 20000\n"),
    );
    let keys = keys();
    let (_, (before, after, fresh)) = run(real(&rig, &[], &keys), async |client: &mut Client| {
        client.initialize().await;
        let open = json!({"cwd": rig.folder, "mcpServers": []});
        let id = client.call("session/new", open.clone()).await["result"]["sessionId"].clone();
        let details = json!({"sessionId": id});
        let before = client.call("_saya/sessionDetails", details.clone()).await;
        let planned = client
            .call(PLAN, json!({"mcp": [{"name": "a", "remove": true}]}))
            .await;
        let apply = json!({"planId": planned["result"]["planId"]});
        client.call(APPLY, apply).await;
        let after = client.call("_saya/sessionDetails", details).await;
        let id = client.call("session/new", open).await["result"]["sessionId"].clone();
        let fresh = client
            .call("_saya/sessionDetails", json!({"sessionId": id}))
            .await;
        (before, after, fresh)
    })
    .await;
    let rows = |answer: &Value| answer["result"]["mcpServers"].clone();
    assert_eq!(rows(&before)[0]["status"], "connected", "{before}");
    assert_eq!(rows(&after), rows(&before), "{after}");
    assert_eq!(rows(&fresh), json!([]), "{fresh}");
}
