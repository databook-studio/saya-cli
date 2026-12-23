//! A prompt that starts with a path reaches the model.

use serde_json::json;

use super::fixture::Rig;
use super::test_client::run;
use crate::commands::coding::parent_turn_provider::Reply;

#[tokio::test]
async fn a_prompt_that_starts_with_a_path_reaches_the_model() {
    let rig = Rig::new("path-message", vec![Reply::Text("it prints")]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let opened = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        let id = opened["result"]["sessionId"].clone();
        let text = "/usr/bin/env what does this do?";
        client
            .call(
                "session/prompt",
                json!({"sessionId": id, "prompt": [{"type": "text", "text": text}]}),
            )
            .await
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    let bodies = rig.provider.bodies();
    assert!(
        bodies[0].contains("/usr/bin/env what does this do?"),
        "{}",
        bodies[0]
    );
}
