//! Transcripts of the extensions: context attach, insert text and session
//! details, each pinned against its recorded fixture.

use serde_json::json;

use super::fixture::Rig;
use super::test_client::run;
use super::transcript_tests::{
    Keep, check, normalised, normalised_keeping, open, without_database_capabilities,
};
use crate::commands::coding::parent_turn_provider::Reply;

#[tokio::test]
async fn context_attach_transcript_is_stable() {
    let rig = Rig::new("tr-context", vec![Reply::Text("It sums orders.")]);
    let (_, (session, transcript)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, json!({})).await;
        let params = json!({
            "sessionId": id,
            "prompt": [{"type": "text", "text": "what does this do?"}],
            "_meta": {"saya": {"context": [{
                "kind": "cell",
                "label": "Cell 3",
                "language": "sql",
                "source": "notebook.ipynb#cell-3",
                "text": "SELECT sum(total) FROM orders",
            }]}},
        });
        client.call("session/prompt", params).await;
        (id.clone(), normalised(client, &id, &rig.folder))
    })
    .await;
    assert!(!session.is_empty());
    check(
        "e2_context_attach",
        &without_database_capabilities(transcript),
    );
}

#[tokio::test]
async fn insert_text_transcript_is_stable() {
    let rig = Rig::new(
        "tr-insert",
        vec![
            Reply::Call {
                name: "insert_into_editor",
                arguments: json!({"text": "SELECT 1", "language": "sql", "target": "newCell"}),
            },
            Reply::Text("Inserted."),
        ],
    );
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let capabilities = json!({"_meta": {"saya": {"insertText": true}}});
        let id = open(client, &rig, capabilities).await;
        let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "add a query"}]});
        client.call("session/prompt", params).await;
        normalised(client, &id, &rig.folder)
    })
    .await;
    check("e4_insert_text", &without_database_capabilities(transcript));
}

#[tokio::test]
async fn session_details_transcript_is_stable() {
    let rig = Rig::new("tr-details", vec![Reply::Text("fine")]);
    std::fs::write(rig.folder.join("AGENTS.md"), "Be brief.\n").unwrap();
    let skill = rig.folder.join(".saya/skills/tidy");
    std::fs::create_dir_all(&skill).unwrap();
    let text = "---\nname: tidy\ndescription: Tidies a parser\n---\nBody.\n";
    std::fs::write(skill.join("SKILL.md"), text).unwrap();
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig, json!({})).await;
        let params =
            json!({"sessionId": id, "prompt": [{"type": "text", "text": "tidy the parser"}]});
        client.call("session/prompt", params).await;
        client
            .call("_saya/sessionDetails", json!({"sessionId": id}))
            .await;
        let keep = Keep {
            usage: true,
            title: true,
            details: true,
            ..Keep::default()
        };
        normalised_keeping(client, &id, &rig.folder, keep)
    })
    .await;
    check(
        "e5_session_details",
        &without_database_capabilities(transcript),
    );
}
