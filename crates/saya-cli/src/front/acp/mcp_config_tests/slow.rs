//! Servers that take their time: a test waits for one, a chat does not.

use std::time::Duration;

use super::running::{assert_all_gone, pids, saved, script, test_saved};
use super::*;

/// Answers as `running::ANSWERS` does, after `seconds`.
fn answers_after(seconds: &str) -> String {
    format!("sleep {seconds}\n{}", super::running::ANSWERS)
}

fn plain(rig: &Rig, command: &str, extra: &str) {
    rig.write_config(
        "config.toml",
        &format!("[mcp_servers.a]\ncommand = '{command}'\n{extra}"),
    );
}

fn say(id: &Value) -> Value {
    json!({"sessionId": id, "prompt": [{"type": "text", "text": "hi"}]})
}

async fn rows(client: &mut Client, id: &Value) -> Value {
    let details = client
        .call("_saya/sessionDetails", json!({"sessionId": id}))
        .await;
    details["result"]["mcpServers"].clone()
}

/// Settings whose first message waits 300 ms for a server that states no time.
fn hurried(rig: &Rig) -> crate::front::acp::server::Settings {
    let mut settings = rig.settings("coding");
    let load = Arc::clone(&settings.runtime);
    settings.runtime = Arc::new(move |cwd| {
        let mut runtime = load(cwd)?;
        runtime.resolved.mcp_servers.first_wait = Duration::from_millis(300);
        Ok(runtime)
    });
    settings
}

async fn open(client: &mut Client, rig: &Rig) -> Value {
    client.initialize().await;
    let params = json!({"cwd": rig.folder, "mcpServers": []});
    client.call("session/new", params).await["result"]["sessionId"].clone()
}

#[tokio::test]
async fn a_test_waits_for_a_server_whose_first_start_is_slow() {
    let rig = Rig::new("mcp-slow-test", vec![]);
    saved(&rig, &script(&rig, "slow.sh", &answers_after("6")), "");
    let result = test_saved(&rig).await;
    assert_eq!(result["ok"], true, "{result}");
    assert_all_gone(&rig);
}

#[tokio::test]
async fn a_test_keeps_to_the_time_the_person_set_and_says_what_ran_out() {
    let rig = Rig::new("mcp-slow-own", vec![]);
    // A busy computer can take seconds to start a script it has not seen.
    let command = script(&rig, "hang.sh", "sleep 300\n");
    saved(&rig, &command, "startup_timeout_ms = 10000\n");
    let result = test_saved(&rig).await;
    assert_eq!(result["ok"], false, "{result}");
    assert_eq!(result["timedOut"], true, "{result}");
    let error = result["error"].as_str().unwrap();
    assert!(
        error.contains("did not answer within 10 s; its first start may take longer"),
        "{error}"
    );
    assert_all_gone(&rig);
}

#[tokio::test]
async fn a_cancelled_test_ends_the_server_and_frees_the_place_for_the_next() {
    const CANCEL: &str = "_saya/mcp/cancelTest";
    let rig = Rig::new("mcp-slow-cancel", vec![]);
    saved(&rig, &script(&rig, "hang.sh", "sleep 300\n"), "");
    run(real(&rig, &[], &keys()), async |client: &mut Client| {
        let hello = client.initialize().await;
        let mcp = &hello["result"]["agentCapabilities"]["_meta"]["saya"]["mcp"];
        assert_eq!(mcp["config"]["cancelTest"], true, "{mcp}");
        let listed = client.call(LIST, json!({})).await;
        let test = json!({"name": "a", "digest": listed["result"]["servers"][0]["digest"]});
        let running = client.begin(TEST, test.clone()).await;
        while pids(&rig).len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let other = client.call(CANCEL, json!({"name": "b"})).await;
        assert_eq!(other["result"], json!({"cancelled": false}));
        let cancelled = client.call(CANCEL, json!({"name": "a"})).await;
        assert_eq!(cancelled["result"], json!({"cancelled": true}));
        assert_all_gone(&rig);
        std::fs::remove_file(rig.root.join("pids")).unwrap();
        // Not `-32001`: the place is free as soon as the cancel is answered.
        let next = client.begin(TEST, test).await;
        let ended = client.finish(running).await;
        assert_eq!(
            ended["result"],
            json!({"ok": false, "error": "the test was stopped", "cancelled": true})
        );
        while pids(&rig).len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        client.call(CANCEL, json!({"name": "a"})).await;
        assert_eq!(client.finish(next).await["result"]["cancelled"], true);
        let again = client.call(CANCEL, json!({"name": "a"})).await;
        assert_eq!(again["result"], json!({"cancelled": false}));
        assert_eq!(code(&client.call(CANCEL, json!({})).await), -32602);
    })
    .await;
    assert_all_gone(&rig);
}

/// What the stop missed must not hold it up: here a program that left the
/// server's group and keeps its output open, so that it never seems to end.
#[tokio::test]
async fn a_cancelled_test_ends_though_something_keeps_the_servers_output_open() {
    let rig = Rig::new("mcp-slow-held", vec![]);
    let body = "perl -MPOSIX -e 'POSIX::setsid(); sleep 20' &\nsleep 300\n";
    saved(&rig, &script(&rig, "held.sh", body), "");
    run(real(&rig, &[], &keys()), async |client: &mut Client| {
        client.initialize().await;
        let listed = client.call(LIST, json!({})).await;
        let test = json!({"name": "a", "digest": listed["result"]["servers"][0]["digest"]});
        let running = client.begin(TEST, test).await;
        while pids(&rig).len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // Long enough for the program to have left the group.
        tokio::time::sleep(Duration::from_millis(500)).await;
        client
            .call("_saya/mcp/cancelTest", json!({"name": "a"}))
            .await;
        assert_eq!(client.finish(running).await["result"]["cancelled"], true);
    })
    .await;
    assert_all_gone(&rig);
}

#[tokio::test]
async fn a_server_ready_after_the_turn_began_joins_the_next_one() {
    use crate::commands::coding::parent_turn_provider::Reply;
    let rig = Rig::new(
        "mcp-slow-chat",
        vec![Reply::Text("one"), Reply::Text("two"), Reply::Text("three")],
    );
    plain(&rig, &script(&rig, "slow.sh", &answers_after("3")), "");
    let (_, (first, last)) = run(hurried(&rig), async |client: &mut Client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", say(&id)).await;
        let first = rows(client, &id).await;
        let mut last = first.clone();
        for _ in 0..200 {
            if last[0]["status"] != "starting" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
            last = rows(client, &id).await;
        }
        client.call("session/prompt", say(&id)).await;
        client.call("session/prompt", say(&id)).await;
        (first, last)
    })
    .await;
    assert_eq!(
        first,
        json!([{"name": "a", "status": "starting", "tools": 0}])
    );
    assert_eq!(
        last,
        json!([{"name": "a", "status": "connected", "tools": 1}])
    );
    let tools: Vec<Vec<Value>> = rig
        .provider
        .bodies()
        .iter()
        .map(|body| serde_json::from_str::<Value>(body).unwrap()["tools"].clone())
        .map(|tools| tools.as_array().unwrap().clone())
        .collect();
    assert!(!json!(tools[0]).to_string().contains("mcp__"), "{tools:?}");
    // The late tools are appended: what the first request sent is a prefix.
    assert_eq!(tools[1][..tools[0].len()], tools[0][..]);
    assert_eq!(tools[1].len(), tools[0].len() + 1);
    assert_eq!(tools[1].last().unwrap()["function"]["name"], "mcp__a__t");
    assert_eq!(tools[2], tools[1]);
    assert_all_gone(&rig);
}

#[tokio::test]
async fn a_chat_closed_while_a_server_starts_leaves_nothing_running() {
    let rig = Rig::new("mcp-slow-closed", vec![]);
    plain(&rig, &script(&rig, "hang.sh", "sleep 300\n"), "");
    run(hurried(&rig), async |client: &mut Client| {
        let id = open(client, &rig).await;
        assert_eq!(rows(client, &id).await[0]["status"], "starting");
        while pids(&rig).len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        client.call("session/close", json!({"sessionId": id})).await;
        // The chat is closed and the connection is still open.
        assert_all_gone(&rig);
    })
    .await;
}

#[tokio::test]
async fn a_chat_says_which_server_ran_out_of_time() {
    let rig = Rig::new("mcp-slow-never", vec![]);
    let command = script(&rig, "hang.sh", "sleep 300\n");
    plain(&rig, &command, "startup_timeout_ms = 500\n");
    let (_, listed) = run(hurried(&rig), async |client: &mut Client| {
        let id = open(client, &rig).await;
        rows(client, &id).await
    })
    .await;
    assert_eq!(
        listed,
        json!([{"name": "a", "status": "failed", "tools": 0, "timedOut": true,
                "error": "the server did not answer within 500 ms; its first start may take longer"}])
    );
}
