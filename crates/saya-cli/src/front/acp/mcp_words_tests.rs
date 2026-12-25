//! A server that does not start is listed as failed, with its own last words,
//! bounded and scrubbed.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};

/// The `mcpServers` of a new session whose one server is `script`.
async fn listed(label: &str, script: &str) -> Value {
    let rig = Rig::new(label, vec![]);
    rig.write_config(
        "config.toml",
        &format!(
            "[mcp_servers.dies]\ncommand = '/bin/sh'\nargs = [\"-c\", '''{script}''']\n\
             startup_timeout_ms = 20000\n"
        ),
    );
    let (_, listed) = run(rig.settings("coding"), async |client: &mut Client| {
        client.initialize().await;
        let opened = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        let id = opened["result"]["sessionId"]
            .as_str()
            .unwrap_or_else(|| panic!("{opened}"))
            .to_owned();
        let answer = client
            .call("_saya/sessionDetails", json!({"sessionId": id}))
            .await;
        answer["result"]["mcpServers"][0].clone()
    })
    .await;
    listed
}

#[tokio::test]
async fn the_servers_last_line_is_part_of_why_it_did_not_start() {
    let server = listed(
        "mcp-words",
        "echo starting >&2; echo API_KEY=sk-live-0123456789abcdef is not accepted >&2; exit 1",
    )
    .await;
    assert_eq!(server["status"], "failed", "{server}");
    let error = server["error"].as_str().unwrap();
    assert!(
        error.contains("the server said: API_KEY=[redacted] is not accepted"),
        "{error}"
    );
    assert!(
        !error.contains("starting") && !error.contains("0123456789abcdef"),
        "{error}"
    );
}

#[tokio::test]
async fn output_that_is_not_protocol_is_said_in_plain_words() {
    let server = listed(
        "mcp-noise",
        "read line; echo Listening on port 3000; sleep 5",
    )
    .await;
    let error = server["error"].as_str().unwrap();
    assert!(error.contains("not a protocol message"), "{error}");
}
