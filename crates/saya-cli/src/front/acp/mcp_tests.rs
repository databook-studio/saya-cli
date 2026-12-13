//! `sessionDetails.mcpServers` and `_saya/mcp/setEnabled`: the configured MCP
//! servers as one session sees them, and the per-session switch that hides a
//! server's tools from the model without touching any configuration file.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

/// A user config with one working server (`alpha`, three tools) and one whose
/// program does not exist (`broken`).
fn configure(rig: &Rig) {
    let binary = crate::mcp::client::fixture::server_binary("acp mcp tests");
    rig.write_config(
        "config.toml",
        &format!(
            "[mcp_servers.alpha]\ncommand = '{}'\nstartup_timeout_ms = 20000\n\
             call_timeout_ms = 20000\n\n[mcp_servers.broken]\ncommand = '/no/such/server'\n\
             startup_timeout_ms = 20000\ncall_timeout_ms = 20000\n",
            binary.display()
        ),
    );
}

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

async fn servers(client: &mut Client, id: &str) -> Value {
    let answer = client
        .call("_saya/sessionDetails", json!({"sessionId": id}))
        .await;
    answer["result"]["mcpServers"].clone()
}

async fn enable(client: &mut Client, id: &str, name: &str, enabled: bool) -> Value {
    let params = json!({"sessionId": id, "name": name, "enabled": enabled});
    client.call("_saya/mcp/setEnabled", params).await
}

fn say(id: &str) -> Value {
    json!({"sessionId": id, "prompt": [{"type": "text", "text": "hi"}]})
}

#[tokio::test]
async fn a_session_with_no_servers_lists_none() {
    let rig = Rig::new("mcp-none", vec![]);
    let (_, listed) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        servers(client, &id).await
    })
    .await;
    assert_eq!(listed, json!([]), "{listed}");
}

#[tokio::test]
async fn each_configured_server_states_how_it_stands() {
    let rig = Rig::new("mcp-status", vec![]);
    configure(&rig);
    let (_, listed) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        servers(client, &id).await
    })
    .await;
    let rows = listed.as_array().expect("an array");
    assert_eq!(rows.len(), 2, "{listed}");
    assert_eq!(
        rows[0],
        json!({"name": "alpha", "status": "connected", "tools": 3})
    );
    assert_eq!(rows[1]["name"], "broken");
    assert_eq!(rows[1]["status"], "failed");
    assert_eq!(rows[1]["tools"], 0);
    let error = rows[1]["error"].as_str().expect("a reason");
    assert!(!error.is_empty() && error.lines().count() == 1, "{error}");
    assert!(!listed.to_string().contains("startup_timeout"), "{listed}");
}

#[tokio::test]
async fn disabling_a_server_hides_its_tools_for_that_session_only() {
    let rig = Rig::new(
        "mcp-toggle",
        vec![Reply::Text("one"), Reply::Text("two"), Reply::Text("three")],
    );
    configure(&rig);
    let (_, (off, on, after_off, after_on)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", say(&id)).await;
        let off = enable(client, &id, "alpha", false).await;
        let after_off = servers(client, &id).await;
        client.call("session/prompt", say(&id)).await;
        let on = enable(client, &id, "alpha", true).await;
        let after_on = servers(client, &id).await;
        client.call("session/prompt", say(&id)).await;
        (off, on, after_off, after_on)
    })
    .await;
    assert_eq!(off["result"], json!({"enabled": false}), "{off}");
    assert_eq!(on["result"], json!({"enabled": true}), "{on}");
    assert_eq!(after_off[0]["status"], "disabled", "{after_off}");
    assert_eq!(after_off[0]["tools"], 0, "{after_off}");
    assert_eq!(after_on[0]["status"], "connected", "{after_on}");
    let bodies = rig.provider.bodies();
    let offers = |body: &str| body.contains("mcp__alpha__echo");
    assert!(offers(&bodies[0]), "the first request offers the tools");
    assert!(
        !offers(&bodies[1]),
        "the next request after a disable does not"
    );
    assert!(offers(&bodies[2]), "enabling again offers them once more");
}

/// The text of the first failed tool update a prompt produced.
fn failure(client: &Client) -> Option<String> {
    client
        .notes
        .iter()
        .map(|note| &note["params"]["update"])
        .find(|update| {
            update["sessionUpdate"] == "tool_call_update" && update["status"] == "failed"
        })
        .map(|update| update["content"][0]["content"]["text"].to_string())
}

#[tokio::test]
async fn a_switched_off_servers_tool_is_refused_as_unknown_when_called() {
    let call = || Reply::Call {
        name: "mcp__alpha__echo",
        arguments: json!({"text": "hello"}),
    };
    let control = Rig::new("mcp-served", vec![call(), Reply::Text("done")]);
    configure(&control);
    let (_, enabled) = run(control.settings("coding"), async |client| {
        let id = open(client, &control).await;
        client.call("session/prompt", say(&id)).await;
        failure(client)
    })
    .await;
    // The control reaches the server's own consent rule: the call is known.
    assert!(
        enabled
            .as_deref()
            .is_some_and(|text| text.contains("approval")),
        "{enabled:?}"
    );

    let rig = Rig::new("mcp-refused", vec![call(), Reply::Text("done")]);
    configure(&rig);
    let (_, switched) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        enable(client, &id, "alpha", false).await;
        client.call("session/prompt", say(&id)).await;
        failure(client)
    })
    .await;
    let text = switched.expect("the call is reported as failed");
    assert!(
        !text.contains("approval"),
        "the call never reached the server's consent rule: {text}"
    );
}

#[tokio::test]
async fn the_switch_is_one_sessions_and_writes_no_file() {
    let rig = Rig::new("mcp-scope", vec![]);
    configure(&rig);
    let before = std::fs::read_to_string(rig.root.join("config/config.toml")).unwrap();
    let (_, (first, second)) = run(rig.settings("coding"), async |client| {
        let one = open(client, &rig).await;
        // Another folder: a folder holds one live run at a time.
        let other = rig.root.join("repo-two");
        std::fs::create_dir(&other).unwrap();
        let opened = client
            .call("session/new", json!({"cwd": other, "mcpServers": []}))
            .await;
        let two = opened["result"]["sessionId"].as_str().unwrap().to_owned();
        enable(client, &one, "alpha", false).await;
        (servers(client, &one).await, servers(client, &two).await)
    })
    .await;
    assert_eq!(first[0]["status"], "disabled");
    assert_eq!(second[0]["status"], "connected", "{second}");
    let after = std::fs::read_to_string(rig.root.join("config/config.toml")).unwrap();
    assert_eq!(before, after, "the user's configuration is untouched");
}

#[tokio::test]
async fn a_run_the_session_rolls_over_to_keeps_the_switch() {
    let rig = Rig::new("mcp-rollover", vec![Reply::Text("one")]);
    configure(&rig);
    let (_, (after, offers)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        enable(client, &id, "alpha", false).await;
        // A model change restates the run: a new run, composed afresh.
        let params = json!({"sessionId": id, "configId": "model", "value": "gpt-5"});
        client.call("session/set_config_option", params).await;
        let after = servers(client, &id).await;
        client.call("session/prompt", say(&id)).await;
        (after, rig.provider.bodies())
    })
    .await;
    assert_eq!(after[0]["status"], "disabled", "{after}");
    assert!(
        !offers[0].contains("mcp__alpha__echo"),
        "the new run offers no tool of it"
    );
}

#[tokio::test]
async fn bad_requests_are_refused() {
    let rig = Rig::new("mcp-bad", vec![]);
    configure(&rig);
    let (_, answers) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        vec![
            enable(client, &id, "nobody", false).await,
            client
                .call(
                    "_saya/mcp/setEnabled",
                    json!({"sessionId": id, "name": "alpha"}),
                )
                .await,
            client
                .call(
                    "_saya/mcp/setEnabled",
                    json!({"sessionId": id, "enabled": true}),
                )
                .await,
            client
                .call(
                    "_saya/mcp/setEnabled",
                    json!({"sessionId": "ghost", "name": "alpha", "enabled": true}),
                )
                .await,
        ]
    })
    .await;
    for (answer, code) in answers.iter().zip([-32602, -32602, -32602, -32002]) {
        assert_eq!(answer["error"]["code"], code, "{answer}");
    }
}

#[tokio::test]
async fn the_capability_is_advertised() {
    let (_, answer) = run(super::test_client::bare_settings(), async |client| {
        client.initialize().await
    })
    .await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["mcp"];
    assert_eq!(caps["maxServers"], 32, "{answer}");
    assert_eq!(caps["maxErrorChars"], 200, "{answer}");
}

fn echo_call() -> Reply {
    Reply::Call {
        name: "mcp__alpha__echo",
        arguments: json!({"text": "hello"}),
    }
}

#[tokio::test]
async fn an_mcp_call_is_put_to_the_client_and_runs_when_allowed() {
    let rig = Rig::new("mcp-allow", vec![echo_call(), Reply::Text("done")]);
    configure(&rig);
    let (_, (asked, failed)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.policy.push_back(Perm::Select("allow_once"));
        client.call("session/prompt", say(&id)).await;
        (client.asked.clone(), failure(client))
    })
    .await;
    assert_eq!(asked.len(), 1, "one permission request: {asked:?}");
    let ids: Vec<&Value> = asked[0]["params"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| &option["optionId"])
        .collect();
    assert_eq!(ids, ["allow_once", "allow_always", "reject_once"]);
    assert_eq!(failed, None, "the approved call ran");
}

#[tokio::test]
async fn a_rejected_mcp_call_is_declined_after_asking() {
    let rig = Rig::new("mcp-reject", vec![echo_call(), Reply::Text("done")]);
    configure(&rig);
    let (_, (asked, failed)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.policy.push_back(Perm::Select("reject_once"));
        client.call("session/prompt", say(&id)).await;
        (client.asked.len(), failure(client))
    })
    .await;
    assert_eq!(asked, 1);
    assert!(failed.is_some_and(|text| text.contains("approval")));
}
