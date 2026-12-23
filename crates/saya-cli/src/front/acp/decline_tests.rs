//! What the model and the editor are told when the editor says no to a
//! permission request: that they rejected it (a request that ended without
//! their answer keeps the policy's words), and never a claim about a child
//! authority.

use serde_json::json;

use super::fixture::Rig;
use super::test_client::{Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

const GENERIC: &str = "tool call denied by approval policy";
const REJECTED: &str = "the user rejected this call";

#[tokio::test]
async fn a_no_from_the_editor_is_worded_as_an_approval_refusal() {
    for (label, perm, words) in [
        ("reject", Perm::Select("reject_once"), REJECTED),
        ("cancelled", Perm::Cancelled, GENERIC),
        ("error", Perm::Error(-32601), GENERIC),
    ] {
        let script = vec![
            Reply::Write {
                path: "out.txt",
                content: "hello",
            },
            Reply::Text("done"),
        ];
        let rig = Rig::new(&format!("decline-{label}"), script);
        let (_, updates) = run(rig.settings("coding"), async |client| {
            client.policy.push_back(perm.clone());
            client.initialize().await;
            let opened = client
                .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
                .await;
            let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
            let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
            client.call("session/prompt", params).await;
            client
                .notes
                .iter()
                .map(|note| note["params"]["update"].to_string())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .await;
        let told = rig.provider.bodies().last().cloned().unwrap_or_default();
        assert!(told.contains(words), "{label}: the model reads: {told}");
        assert!(!told.contains("child authority"), "{label}: {told}");
        assert!(
            !updates.contains("child authority"),
            "{label}: the editor reads: {updates}"
        );
        assert!(
            updates.contains("approval was not granted"),
            "{label}: {updates}"
        );
    }
}
