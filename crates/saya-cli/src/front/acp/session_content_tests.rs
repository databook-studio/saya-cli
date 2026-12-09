//! Content blocks and the user's commands, through a whole session.

use serde_json::json;

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

async fn new_session(client: &mut Client, cwd: &std::path::Path) -> String {
    client.initialize().await;
    let answer = client
        .call("session/new", json!({"cwd": cwd, "mcpServers": []}))
        .await;
    answer["result"]["sessionId"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_linked_file_and_an_embedded_buffer_reach_the_model() {
    let rig = Rig::new("blocks-e2e", vec![Reply::Text("seen")]);
    std::fs::write(rig.folder.join("notes.txt"), "needle-from-disk").unwrap();
    let (_, bodies) = run(rig.settings("coding"), async |client| {
        let id = new_session(client, &rig.folder).await;
        let params = json!({"sessionId": id, "prompt": [
            {"type": "text", "text": "look"},
            {"type": "resource_link", "name": "n", "uri": format!("file://{}", rig.folder.join("notes.txt").display())},
            {"type": "resource", "resource": {"uri": format!("file://{}", rig.folder.join("a.rs").display()), "text": "needle-from-buffer"}},
        ]});
        let answer = client.call("session/prompt", params).await;
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        rig.provider.bodies()
    })
    .await;
    assert!(
        bodies[0].contains("needle-from-disk"),
        "the linked file is read"
    );
    assert!(
        bodies[0].contains("needle-from-buffer"),
        "the editor's buffer is sent"
    );
}

#[tokio::test]
async fn a_session_lists_the_users_commands() {
    let rig = Rig::new("commands-e2e", vec![]);
    let dir = rig.folder.join(".saya/commands");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("ship.md"),
        "---\ndescription: Ship it\n---\nShip.\n",
    )
    .unwrap();
    let (_, notes) = run(rig.settings("coding"), async |client| {
        new_session(client, &rig.folder).await;
        client.notes_until(1).await.to_vec()
    })
    .await;
    let update = &notes[0]["params"]["update"];
    assert_eq!(update["sessionUpdate"], "available_commands_update");
    assert!(update["availableCommands"].to_string().contains("ship"));
}
