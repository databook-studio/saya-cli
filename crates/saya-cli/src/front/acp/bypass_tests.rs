//! Bypass permissions over the protocol: offered and accepted only when the
//! user's own config opts in, and then exactly the posture the terminal's
//! `bypass` is.

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

const OPT_IN: &str = "[permissions]\nallow_bypass_in_editors = true\n";

async fn open(client: &mut Client, rig: &Rig) -> (String, Value) {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    let id = opened["result"]["sessionId"]
        .as_str()
        .unwrap_or_else(|| panic!("no session: {opened}"))
        .to_owned();
    (id, opened)
}

fn ids(modes: &Value) -> Vec<String> {
    modes["availableModes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_owned())
        .collect()
}

async fn set_mode(client: &mut Client, id: &str, mode: &str) -> Value {
    client
        .call("session/set_mode", json!({"sessionId": id, "modeId": mode}))
        .await
}

async fn say(client: &mut Client, id: &str, text: &str) -> Value {
    let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": text}]});
    client.call("session/prompt", params).await
}

fn mode_updates(client: &Client) -> Vec<String> {
    client
        .notes
        .iter()
        .map(|n| &n["params"]["update"])
        .filter(|u| u["sessionUpdate"] == "current_mode_update")
        .filter_map(|u| u["currentModeId"].as_str().map(str::to_owned))
        .collect()
}

fn write_script() -> Vec<Reply> {
    vec![
        Reply::Write {
            path: "out.txt",
            content: "hello",
        },
        Reply::Text("done"),
    ]
}

#[tokio::test]
async fn without_the_opt_in_bypass_is_never_listed_and_always_refused() {
    let rig = Rig::new("byp-off", vec![]);
    let (_, (modes, direct, option, option_values)) = run(rig.settings("coding"), async |c| {
        let (id, opened) = open(c, &rig).await;
        let direct = set_mode(c, &id, "bypass").await;
        let params = json!({"sessionId": id, "configId": "mode", "value": "bypass"});
        let option = c.call("session/set_config_option", params).await;
        let values = opened["result"]["configOptions"][0]["options"].to_string();
        (opened["result"]["modes"].clone(), direct, option, values)
    })
    .await;
    assert_eq!(ids(&modes), ["ask", "accept-edits", "read-only", "plan"]);
    assert!(!option_values.contains("bypass"), "{option_values}");
    assert_eq!(direct["error"]["code"], -32602, "{direct}");
    assert_eq!(option["error"]["code"], -32602, "{option}");
}

#[tokio::test]
async fn a_project_file_cannot_turn_bypass_on() {
    let rig = Rig::new("byp-project", vec![]);
    std::fs::create_dir_all(rig.folder.join(".saya")).unwrap();
    std::fs::write(rig.folder.join(".saya/config.toml"), OPT_IN).unwrap();
    let settings = rig.settings("coding");
    let loaded = (settings.runtime)(&rig.folder).expect("the runtime loads");
    assert!(
        loaded
            .resolved
            .ignored_project_overrides
            .iter()
            .any(|n| n == "permissions"),
        "the project statement is read, then ignored"
    );
    let (_, (modes, direct)) = run(settings, async |c| {
        let (id, opened) = open(c, &rig).await;
        (
            opened["result"]["modes"].clone(),
            set_mode(c, &id, "bypass").await,
        )
    })
    .await;
    assert!(!ids(&modes).contains(&"bypass".to_owned()), "{modes}");
    assert_eq!(direct["error"]["code"], -32602, "{direct}");
}

#[tokio::test]
async fn the_users_opt_in_lists_bypass_flagged_dangerous_and_last() {
    let rig = Rig::new("byp-on-list", vec![]);
    rig.write_config("config.toml", OPT_IN);
    let (_, (modes, option)) = run(rig.settings("coding"), async |c| {
        let (_, opened) = open(c, &rig).await;
        (
            opened["result"]["modes"].clone(),
            opened["result"]["configOptions"][0].clone(),
        )
    })
    .await;
    assert_eq!(modes["currentModeId"], "ask");
    assert_eq!(
        ids(&modes),
        ["ask", "accept-edits", "read-only", "plan", "bypass"]
    );
    let row = &modes["availableModes"][4];
    assert_eq!(row["name"], "Bypass permissions");
    assert_eq!(row["_meta"]["saya"]["dangerous"], true, "{row}");
    assert!(option["options"].to_string().contains("bypass"), "{option}");
}

#[tokio::test]
async fn set_mode_bypass_is_announced_and_edits_run_unasked() {
    let rig = Rig::new("byp-on-run", write_script());
    rig.write_config("config.toml", OPT_IN);
    let (_, (accepted, asked, updates)) = run(rig.settings("coding"), async |c| {
        let (id, _) = open(c, &rig).await;
        let accepted = set_mode(c, &id, "bypass").await;
        say(c, &id, "go").await;
        (accepted, c.asked.len(), mode_updates(c))
    })
    .await;
    assert!(accepted["result"].is_object(), "{accepted}");
    assert_eq!(updates, ["bypass"]);
    assert_eq!(asked, 0, "bypass puts nothing to the editor");
    assert!(rig.folder.join("out.txt").exists());
}

#[tokio::test]
async fn the_mode_config_option_and_a_slash_line_reach_bypass_when_allowed() {
    let rig = Rig::new("byp-on-paths", vec![]);
    rig.write_config("config.toml", OPT_IN);
    let (_, (option, after_slash)) = run(rig.settings("coding"), async |c| {
        let (id, _) = open(c, &rig).await;
        let params = json!({"sessionId": id, "configId": "mode", "value": "bypass"});
        let option = c.call("session/set_config_option", params).await;
        set_mode(c, &id, "ask").await;
        say(c, &id, "/mode bypass").await;
        (option, mode_updates(c))
    })
    .await;
    assert_eq!(
        option["result"]["configOptions"][0]["currentValue"],
        "bypass"
    );
    assert_eq!(after_slash, ["bypass", "ask", "bypass"]);
}

#[tokio::test]
async fn a_new_chat_never_starts_in_bypass() {
    let rig = Rig::new("byp-new-chat", vec![]);
    rig.write_config("config.toml", OPT_IN);
    let (_, (first, second)) = run(rig.settings("coding"), async |c| {
        let (id, _) = open(c, &rig).await;
        set_mode(c, &id, "bypass").await;
        let again = c
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        (id, again["result"]["modes"]["currentModeId"].clone())
    })
    .await;
    assert!(!first.is_empty());
    assert_eq!(second, "ask");
}

#[tokio::test]
async fn the_capability_states_whether_bypass_is_allowed() {
    let off = Rig::new("byp-cap-off", vec![]);
    let (_, answer) = run(off.settings("coding"), async |c| c.initialize().await).await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"];
    assert_eq!(caps["bypass"], json!({"allowed": false}), "{answer}");

    let on = Rig::new("byp-cap-on", vec![]);
    on.write_config("config.toml", OPT_IN);
    let (_, answer) = run(on.settings("coding"), async |c| c.initialize().await).await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"];
    assert_eq!(caps["bypass"], json!({"allowed": true}), "{answer}");
}
