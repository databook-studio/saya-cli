//! A build without the `databases` feature neither advertises, reads nor
//! answers the database extensions.

use serde_json::json;

use super::super::fixture::Rig;
use super::super::test_client::run;
use crate::commands::coding::parent_turn_provider::Reply;

#[tokio::test]
async fn nothing_is_advertised_and_a_hosts_connections_are_never_read() {
    let rig = Rig::new("none-db", vec![Reply::Text("hello")]);
    let (_, (init, opened, said)) = run(rig.settings("coding"), async |client| {
        let caps = json!({"_meta": {"saya": {"sqlEvents": true}}});
        let init = client.initialize_with(caps).await;
        // Malformed on purpose: a build that read it would refuse the session.
        let params = json!({"cwd": rig.folder, "mcpServers": [],
            "_meta": {"saya": {"connections": "not even a list"}}});
        let opened = client.call("session/new", params).await;
        let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
        let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "hi"}]});
        let said = client.call("session/prompt", prompt).await;
        (init, opened, said)
    })
    .await;
    let saya = &init["result"]["agentCapabilities"]["_meta"]["saya"];
    assert!(
        saya.get("hostConnections").is_none() && saya.get("sqlEvents").is_none(),
        "{init}"
    );
    assert!(opened.get("error").is_none(), "{opened}");
    assert_eq!(said["result"]["stopReason"], "end_turn");
    let bodies = rig.provider.bodies().join("");
    assert!(!bodies.contains("connections") && !bodies.contains("bounded_sql_query"));
}

#[tokio::test]
async fn a_default_profile_in_the_users_config_never_blocks_a_session() {
    let rig = Rig::new("none-profile", vec![Reply::Text("hello")]);
    // A user config written for the database build: it names a profile, and
    // the connections file defines it. This build reads neither.
    rig.write_config("config.toml", "default_profile = \"pagila\"\n");
    rig.write_config(
        "connections.toml",
        "[profiles.pagila]\ntype = \"sqlite\"\npath = \"pagila.db\"\n",
    );
    let (_, (opened, said)) = run(rig.settings("coding"), async |client| {
        client.initialize_with(json!({})).await;
        let params = json!({"cwd": rig.folder, "mcpServers": []});
        let opened = client.call("session/new", params).await;
        let id = opened["result"]["sessionId"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "hi"}]});
        (opened, client.call("session/prompt", prompt).await)
    })
    .await;
    assert!(opened.get("error").is_none(), "{opened}");
    assert_eq!(said["result"]["stopReason"], "end_turn", "{said}");
}
