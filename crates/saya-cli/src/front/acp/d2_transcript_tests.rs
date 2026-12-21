//! Recorded transcripts of the round-3 engine-state extensions: child
//! sessions, jobs, MCP servers and grants. Like the other transcripts they are
//! replayed against the engine, so a fixture cannot drift.

use saya_config::{SavedRule, SavedRulesStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use super::transcript_tests::{Keep, check, normalised_keeping, without_database_capabilities};
use crate::commands::coding::parent_turn_provider::Reply;

async fn open(client: &mut Client, rig: &Rig, capabilities: Value) -> String {
    client.initialize_with(capabilities).await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn say(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

/// The transcript with `others` (ids that are random per run) named by their
/// placeholders, and the capabilities every build shares.
fn recorded(client: &Client, session: &str, rig: &Rig, others: &[(&str, &str)]) -> Value {
    let keep = Keep {
        extensions: true,
        choices: true,
        engine_state: true,
        ..Keep::default()
    };
    let mut text = normalised_keeping(client, session, &rig.folder, keep).to_string();
    for (id, placeholder) in others {
        text = text.replace(id, placeholder);
    }
    without_database_capabilities(serde_json::from_str(&text).unwrap())
}

#[tokio::test]
async fn grants_transcript_is_stable() {
    let rig = Rig::new(
        "d2-grants",
        vec![
            Reply::Call {
                name: "shell",
                arguments: json!({"command": "mkdir -p one"}),
            },
            Reply::Text("done"),
        ],
    );
    let rule = SavedRule {
        prefix: "cargo test".to_owned(),
        saved_at: "2026-12-04T10:00:00Z".to_owned(),
        session: "earlier".to_owned(),
    };
    let store: SavedRulesStore = crate::always_allow::store_in(&rig.root, &rig.folder);
    assert_eq!(store.save(rule), Ok(true));
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_always"));
        let id = open(client, &rig, json!({})).await;
        client
            .call("session/prompt", say(&id, "make a folder"))
            .await;
        let listed = client
            .call("_saya/grants/list", json!({"sessionId": id}))
            .await;
        for grant in listed["result"]["grants"].as_array().unwrap() {
            let params = json!({"sessionId": id, "id": grant["id"]});
            client.call("_saya/grants/remove", params).await;
        }
        client
            .call("_saya/grants/list", json!({"sessionId": id}))
            .await;
        recorded(client, &id, &rig, &[])
    })
    .await;
    check("d2_grants", &transcript);
}

#[tokio::test]
async fn mcp_transcript_is_stable() {
    let rig = Rig::new("d2-mcp", vec![]);
    let binary = crate::mcp::client::fixture::server_binary("acp mcp transcript");
    rig.write_config(
        "config.toml",
        &format!(
            "[mcp_servers.alpha]\ncommand = '{}'\nstartup_timeout_ms = 20000\n\
             call_timeout_ms = 20000\n\n[mcp_servers.broken]\ncommand = '/no/such/server'\n\
             startup_timeout_ms = 20000\ncall_timeout_ms = 20000\n",
            binary.display()
        ),
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, json!({})).await;
        let details = || json!({"sessionId": id});
        client.call("_saya/sessionDetails", details()).await;
        let off = json!({"sessionId": id, "name": "alpha", "enabled": false});
        client.call("_saya/mcp/setEnabled", off).await;
        client.call("_saya/sessionDetails", details()).await;
        let mut transcript = recorded(client, &id, &rig, &[]);
        // The reason a server failed is the operating system's own words.
        for entry in transcript.as_array_mut().unwrap() {
            let rows = entry["frame"].pointer_mut("/result/mcpServers");
            for row in rows.and_then(Value::as_array_mut).into_iter().flatten() {
                if row.get("error").is_some() {
                    row["error"] = json!("<elided>");
                }
            }
        }
        transcript
    })
    .await;
    check("d2_mcp", &transcript);
}

/// The recorded job command, and its `cmd.exe` spelling: no `;` separator
/// there, and a space before `&&` would be echoed.
const JOB_COMMAND: &str = "echo job-output; exit 3";
const CMD_JOB_COMMAND: &str = "echo job-output&&exit 3";

/// Brings what `cmd.exe` was given and printed back to the recorded form.
fn as_recorded(value: &mut Value) {
    match value {
        Value::String(text) => *text = text.replace(CMD_JOB_COMMAND, JOB_COMMAND),
        Value::Array(items) => items.iter_mut().for_each(as_recorded),
        Value::Object(map) => {
            // The job's output, one byte longer for the carriage return.
            if map.get("text") == Some(&json!("job-output\r\n")) {
                map.insert("text".to_owned(), json!("job-output\n"));
                for key in ["totalBytes", "nextOffset"] {
                    if map.get(key) == Some(&json!(12)) {
                        map.insert(key.to_owned(), json!(11));
                    }
                }
            }
            map.values_mut().for_each(as_recorded);
        }
        _ => {}
    }
}

#[tokio::test]
async fn jobs_transcript_is_stable() {
    let command = if cfg!(windows) {
        CMD_JOB_COMMAND
    } else {
        JOB_COMMAND
    };
    let rig = Rig::new(
        "d2-jobs",
        vec![
            Reply::Call {
                name: "shell",
                arguments: json!({"command": command, "run_in_background": true}),
            },
            Reply::Text("started it"),
        ],
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("allow_once"));
        let id = open(client, &rig, json!({})).await;
        client.call("session/prompt", say(&id, "run it")).await;
        let listed = client
            .call("_saya/jobs/list", json!({"sessionId": id}))
            .await;
        let job = listed["result"]["jobs"][0]["id"].clone();
        client
            .call("_saya/jobs/output", json!({"jobId": job, "offset": 0}))
            .await;
        client.call("_saya/jobs/stop", json!({"jobId": job})).await;
        let mut transcript = recorded(client, &id, &rig, &[]);
        // The time a job started is the clock's, not the engine's.
        for entry in transcript.as_array_mut().unwrap() {
            let jobs = entry["frame"]
                .pointer_mut("/result/jobs")
                .and_then(Value::as_array_mut);
            for row in jobs.into_iter().flatten() {
                row["startedAt"] = json!("<time>");
            }
        }
        // A job still running when the model answers is waited for, and the
        // model is asked once more: that reply depends on the job's speed.
        transcript.as_array_mut().unwrap().retain(|entry| {
            entry["frame"]["params"]["update"]["content"]["text"] != "turn 2 answered"
        });
        if cfg!(windows) {
            as_recorded(&mut transcript);
        }
        transcript
    })
    .await;
    check("d2_jobs", &transcript);
}

#[tokio::test]
async fn child_session_transcript_is_stable() {
    let rig = Rig::new(
        "d2-child",
        vec![
            Reply::Call {
                name: "helpers",
                arguments: json!({
                    "description": "look around",
                    "prompt": "find the tracked file in this folder",
                    "subagent_type": "explore",
                }),
            },
            Reply::Call {
                name: "glob",
                arguments: json!({"pattern": "*"}),
            },
            Reply::Text("the helper found nothing tracked"),
            Reply::Text("root done"),
        ],
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, json!({})).await;
        let ask = "use a helper to find where the tracked file is";
        client.call("session/prompt", say(&id, ask)).await;
        let child = client
            .notes
            .iter()
            .find(|note| note["method"] == "_saya/childSession")
            .map(|note| {
                note["params"]["childSessionId"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .expect("a helper was announced");
        let load = json!({"sessionId": child, "cwd": rig.folder, "mcpServers": []});
        client.call("session/load", load).await;
        client.call("session/prompt", say(&child, "hello")).await;
        client
            .call("session/close", json!({"sessionId": child}))
            .await;
        recorded(client, &id, &rig, &[(&child, "<child>")])
    })
    .await;
    check("d2_child", &transcript);
}
