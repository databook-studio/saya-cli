//! What the shared-folder rows script and read: open, prompt and close a chat,
//! the tools a request offered, and the folder's lock as another process sees
//! it.

use std::fs::File;

use saya_harness::coding::local::LocalRoot;
use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::Client;

pub(super) fn say(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

/// One `session/new` over the rig's folder: the whole result.
pub(super) async fn new_chat(client: &mut Client, rig: &Rig) -> Value {
    client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await["result"]
        .clone()
}

pub(super) fn id_of(opened: &Value) -> String {
    opened["sessionId"]
        .as_str()
        .expect("a session id")
        .to_owned()
}

pub(super) async fn close(client: &mut Client, id: &str) {
    let closed = client.call("session/close", json!({"sessionId": id})).await;
    assert_eq!(closed["result"], json!({}), "{closed}");
}

/// The tools the request at `body` offered the model.
pub(super) fn offered(body: &str) -> Vec<String> {
    let request: Value = serde_json::from_str(body).expect("a request body");
    request["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_owned))
        .collect()
}

/// Prompts `id` once and returns the tools that prompt's request offered.
pub(super) async fn offered_to(client: &mut Client, rig: &Rig, id: &str) -> Vec<String> {
    let before = rig.provider.bodies().len();
    let answer = client.call("session/prompt", say(id, "hello")).await;
    assert!(answer["result"].is_object(), "{answer}");
    offered(&rig.provider.bodies()[before])
}

pub(super) fn writes_files(tools: &[String]) -> bool {
    ["edit", "write", "shell"]
        .iter()
        .all(|name| tools.iter().any(|tool| tool == name))
}

fn private_directory(path: &std::path::Path) {
    std::fs::create_dir_all(path).expect("the directory creates");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
            .expect("the directory is private");
    }
}

/// The lock file of the rig's folder, opened as a process of its own would: a
/// second open file description, which the lock refuses whoever holds it.
pub(super) fn lock_file(rig: &Rig) -> File {
    let state = rig.root.join("coding");
    private_directory(&state);
    let root = LocalRoot::open(&rig.folder, &state).expect("the folder is an in-place root");
    let leases = state.join("inplace-leases");
    private_directory(&leases);
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(leases.join(format!("{}.lock", root.id().as_str())))
        .expect("the lock file opens")
}

/// Whether somebody holds the folder against another process right now.
pub(super) fn held(rig: &Rig) -> bool {
    lock_file(rig).try_lock().is_err()
}
