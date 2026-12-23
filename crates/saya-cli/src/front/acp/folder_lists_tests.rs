//! `_saya/skills/list` and `_saya/commands/list` for a folder no session has
//! been opened on: what a session opened there would list, with none made.

use std::fs;

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, run};

fn write(rig: &Rig, path: &str, text: &str) {
    let path = rig.folder.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

async fn announced(client: &mut Client) -> Value {
    loop {
        let update = client
            .notes
            .iter()
            .map(|note| &note["params"]["update"])
            .find(|update| update["sessionUpdate"] == "available_commands_update");
        if let Some(update) = update {
            return update["availableCommands"].clone();
        }
        let seen = client.notes.len() + 1;
        client.notes_until(seen).await;
    }
}

#[tokio::test]
async fn a_folder_lists_what_a_session_opened_there_would_and_opens_none() {
    let rig = Rig::new("folder-lists", vec![]);
    rig.write_config_skill("deploy", "Ship it.");
    write(
        &rig,
        ".saya/skills/tidy/SKILL.md",
        "---\nname: tidy\ndescription: tidy up\n---\nTidy.\n",
    );
    write(&rig, ".saya/commands/greet.md", "Say hello.\n");
    let folder = json!({"cwd": rig.folder});

    let (_, ()) = run(rig.settings("coding"), async |client| {
        let init = client.initialize().await;
        let saya = &init["result"]["agentCapabilities"]["_meta"]["saya"];
        assert_eq!(saya["skills"]["byFolder"], true, "{init}");
        assert_eq!(saya["commands"]["byFolder"], true, "{init}");

        let commands = client.call("_saya/commands/list", folder.clone()).await;
        let skills = client.call("_saya/skills/list", folder.clone()).await;
        let listed = client.call("session/list", folder.clone()).await;
        assert_eq!(listed["result"]["sessions"], json!([]), "{listed}");

        let mut params = folder.clone();
        params["mcpServers"] = json!([]);
        let opened = client.call("session/new", params).await;
        let id = opened["result"]["sessionId"].clone();
        let of_session = client
            .call("_saya/skills/list", json!({"sessionId": id}))
            .await;
        assert_eq!(skills["result"], of_session["result"], "{skills}");
        let update = announced(client).await;
        assert_eq!(commands["result"]["availableCommands"], update);
        let names: Vec<&str> = update
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|row| row["name"].as_str())
            .collect();
        for name in ["greet", "help", "deploy", "tidy"] {
            assert!(names.contains(&name), "{names:?}");
        }
    })
    .await;
}

#[tokio::test]
async fn a_folder_that_is_not_one_is_refused() {
    let rig = Rig::new("folder-lists-bad", vec![]);
    run(rig.settings("coding"), async |client| {
        client.initialize().await;
        for method in ["_saya/commands/list", "_saya/skills/list"] {
            for params in [
                json!({}),
                json!({"cwd": "relative"}),
                json!({"cwd": rig.folder.join("missing")}),
            ] {
                let answer = client.call(method, params.clone()).await;
                assert_eq!(answer["error"]["code"], -32602, "{method} {params}");
            }
        }
    })
    .await;
}
