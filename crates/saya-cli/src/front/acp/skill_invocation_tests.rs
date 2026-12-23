//! `/<skill> words` over the protocol runs the skill as an ordinary turn, and
//! skills are offered in `available_commands_update`.

use std::fs;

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

fn prompt(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

fn command_file(rig: &Rig, name: &str, body: &str) {
    let dir = rig.folder.join(".saya/commands");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{name}.md")), body).unwrap();
}

#[tokio::test]
async fn a_skill_line_runs_the_skill_with_the_users_words() {
    let rig = Rig::new("skill-line", vec![Reply::Text("done")]);
    rig.write_config_skill("deploy", "Ship it carefully. See @notes.txt");
    fs::write(rig.folder.join("notes.txt"), "NOTES-MARKER").unwrap();
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .call("session/prompt", prompt(&id, "/deploy to staging"))
            .await
    })
    .await;
    assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    let body = &rig.provider.bodies()[0];
    assert!(body.contains("/deploy to staging"), "{body}");
    assert!(body.contains("Ship it carefully."), "{body}");
    assert!(body.contains("user's skill file deploy/SKILL.md"), "{body}");
    assert!(
        !body.contains("NOTES-MARKER"),
        "skill text attaches no file: {body}"
    );
}

#[tokio::test]
async fn an_own_command_keeps_its_name_over_a_skill() {
    let rig = Rig::new("skill-own", vec![Reply::Text("done")]);
    rig.write_config_skill("deploy", "SKILL-BODY");
    command_file(&rig, "deploy", "COMMAND-BODY $ARGUMENTS");
    let _ = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client
            .call("session/prompt", prompt(&id, "/deploy x"))
            .await
    })
    .await;
    let body = &rig.provider.bodies()[0];
    assert!(body.contains("COMMAND-BODY x"), "{body}");
    assert!(!body.contains("SKILL-BODY"), "{body}");
}

#[tokio::test]
async fn skills_are_announced_as_commands_marked_as_skills() {
    let rig = Rig::new("skill-listed", vec![]);
    rig.write_config_skill("deploy", "Ship it.");
    rig.write_config_skill("help", "Shadowed by the built-in.");
    let (_, notes) = run(rig.settings("coding"), async |client| {
        open(client, &rig).await;
        client.notes_until(1).await.to_vec()
    })
    .await;
    let list = notes
        .iter()
        .map(|n| &n["params"]["update"])
        .find(|u| u["sessionUpdate"] == "available_commands_update")
        .expect("the commands are announced")["availableCommands"]
        .as_array()
        .unwrap()
        .clone();
    let skill = list.iter().find(|c| c["name"] == "deploy").expect("listed");
    assert_eq!(skill["description"], "about deploy");
    assert_eq!(skill["_meta"]["saya"]["kind"], "skill", "{skill}");
    let helps: Vec<&Value> = list.iter().filter(|c| c["name"] == "help").collect();
    assert_eq!(helps.len(), 1, "{list:?}");
    assert!(helps[0]["_meta"].is_null(), "the built-in keeps the name");
}
