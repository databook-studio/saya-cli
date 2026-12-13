//! `_saya/sessionDetails`: what the host's popover and skills list read, only
//! from what the engine knows, bounded.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn skill(rig: &Rig, name: &str, description: &str) {
    let dir = rig.folder.join(".saya/skills").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let text = format!("---\nname: {name}\ndescription: {description}\n---\nBody.\n");
    std::fs::write(dir.join("SKILL.md"), text).unwrap();
}

async fn details(client: &mut Client, id: &str) -> Value {
    client
        .call("_saya/sessionDetails", json!({"sessionId": id}))
        .await
}

#[tokio::test]
async fn initialize_advertises_the_request_with_its_bounds() {
    let (_, answer) = run(super::test_client::bare_settings(), async |client| {
        client.initialize().await
    })
    .await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["sessionDetails"];
    assert_eq!(caps["maxInstructionFiles"], 64, "{answer}");
    assert_eq!(caps["maxSkills"], 256, "{answer}");
    assert_eq!(caps["maxDescriptionChars"], 200, "{answer}");
}

#[tokio::test]
async fn it_names_the_instruction_files_and_skills_the_session_loaded() {
    let rig = Rig::new("details-files", vec![]);
    std::fs::write(rig.folder.join("AGENTS.md"), "Be brief.\n").unwrap();
    skill(&rig, "tidy", "Tidies a parser");
    let long = "d".repeat(600);
    skill(&rig, "wordy", &long);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        details(client, &id).await
    })
    .await;
    let result = &answer["result"];
    assert_eq!(
        result["instructionFiles"],
        json!([{"path": "AGENTS.md", "bytes": 10}]),
        "{answer}"
    );
    let skills = result["skills"].as_array().expect("skills");
    let named = |name: &str| skills.iter().find(|s| s["name"] == name).cloned();
    assert_eq!(named("tidy").unwrap()["description"], "Tidies a parser");
    let wordy = named("wordy").unwrap();
    assert!(
        wordy["description"].as_str().unwrap().chars().count() <= 200,
        "{wordy}"
    );
}

#[tokio::test]
async fn context_states_the_window_the_measured_use_and_labelled_estimates() {
    let rig = Rig::new("details-context", vec![Reply::Text("fine")]);
    std::fs::write(rig.folder.join("AGENTS.md"), "x".repeat(400)).unwrap();
    let (_, (before, after)) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        let before = details(client, &id).await;
        let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "hi"}]});
        client.call("session/prompt", params).await;
        (before, details(client, &id).await)
    })
    .await;
    let context = &before["result"]["context"];
    assert_eq!(context["windowTokens"], 128_000, "{before}");
    assert!(
        context.get("usedTokens").is_none(),
        "nothing measured yet: {before}"
    );
    let after = &after["result"]["context"];
    assert_eq!(after["usedTokens"], 10, "{after}");
    let parts = after["parts"].as_array().expect("parts");
    let kinds: Vec<&str> = parts.iter().filter_map(|p| p["kind"].as_str()).collect();
    assert!(
        kinds.contains(&"instructions") && kinds.contains(&"messages"),
        "{kinds:?}"
    );
    assert!(
        parts.iter().all(|part| part["estimated"] == true),
        "{parts:?}"
    );
    let instructions = parts.iter().find(|p| p["kind"] == "instructions").unwrap();
    assert!(
        instructions["tokens"].as_u64().unwrap() >= 100,
        "{instructions}"
    );
}

#[tokio::test]
async fn memory_states_whether_it_is_on() {
    let rig = Rig::new("details-memory", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        details(client, &id).await
    })
    .await;
    assert_eq!(answer["result"]["memory"]["enabled"], false, "{answer}");
}

#[tokio::test]
async fn an_unknown_session_and_a_missing_id_are_refused() {
    let rig = Rig::new("details-refused", vec![]);
    let (_, (unknown, missing)) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let unknown = details(client, "nope").await;
        let missing = client.call("_saya/sessionDetails", json!({})).await;
        (unknown, missing)
    })
    .await;
    assert_eq!(unknown["error"]["code"], -32002, "{unknown}");
    assert_eq!(missing["error"]["code"], -32602, "{missing}");
}
