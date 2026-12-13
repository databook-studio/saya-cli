//! `session/set_config_option`: the model (from the catalogue only) and the
//! mode (the rules of `session/set_mode`); anything else is refused naming it.

use serde_json::{Value, json};

use super::fixture::{MODEL, Rig};
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

fn prompt(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

async fn open(client: &mut Client, rig: &Rig) -> (String, Value) {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
    (id, opened)
}

fn option<'a>(options: &'a Value, id: &str) -> &'a Value {
    options
        .as_array()
        .and_then(|all| all.iter().find(|option| option["id"] == id))
        .unwrap_or_else(|| panic!("no option {id}: {options}"))
}

#[tokio::test]
async fn a_new_session_offers_the_mode_and_the_model_as_config_options() {
    let rig = Rig::new("cfg-new", vec![]);
    let (_, (_, opened)) = run(rig.settings("coding"), async |client| {
        open(client, &rig).await
    })
    .await;
    let options = &opened["result"]["configOptions"];
    let mode = option(options, "mode");
    assert_eq!(mode["type"], "select");
    assert_eq!(mode["category"], "mode");
    assert_eq!(mode["currentValue"], "ask");
    let values: Vec<&str> = mode["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["value"].as_str().unwrap())
        .collect();
    assert_eq!(values, ["ask", "accept-edits", "read-only", "plan"]);
    let model = option(options, "model");
    assert_eq!(model["category"], "model");
    assert_eq!(model["currentValue"], MODEL);
    assert!(
        model["options"].as_array().unwrap().len() > 1,
        "the catalogue is offered: {model}"
    );
}

#[tokio::test]
async fn setting_the_mode_answers_every_option_and_announces_the_change() {
    let rig = Rig::new("cfg-mode", vec![]);
    let (_, (answer, notes)) = run(rig.settings("coding"), async |client| {
        let (id, _) = open(client, &rig).await;
        let answer = client
            .call(
                "session/set_config_option",
                json!({"sessionId": id, "configId": "mode", "value": "read-only"}),
            )
            .await;
        client.notes_until(3).await;
        (answer, client.notes.clone())
    })
    .await;
    let options = &answer["result"]["configOptions"];
    assert_eq!(
        option(options, "mode")["currentValue"],
        "read-only",
        "{answer}"
    );
    assert!(option(options, "model")["options"].is_array());
    let tags: Vec<&str> = notes
        .iter()
        .filter_map(|n| n["params"]["update"]["sessionUpdate"].as_str())
        .collect();
    assert!(tags.contains(&"current_mode_update"), "{tags:?}");
    assert!(tags.contains(&"config_option_update"), "{tags:?}");
}

#[tokio::test]
async fn bypass_and_unoffered_values_are_invalid_params() {
    let rig = Rig::new("cfg-bypass", vec![]);
    let (_, answers) = run(rig.settings("coding"), async |client| {
        let (id, _) = open(client, &rig).await;
        let mut answers = Vec::new();
        for (config, value) in [
            ("mode", "bypass"),
            ("mode", "never"),
            ("model", "no-such-model-anywhere"),
        ] {
            let params = json!({"sessionId": id, "configId": config, "value": value});
            answers.push(client.call("session/set_config_option", params).await);
        }
        answers
    })
    .await;
    for answer in answers {
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
    }
}

#[tokio::test]
async fn a_narrowed_session_is_never_widened_by_a_config_option() {
    let rig = Rig::new("cfg-narrow", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        let (id, _) = open(client, &rig).await;
        for value in ["read-only", "accept-edits"] {
            let params = json!({"sessionId": id, "configId": "mode", "value": value});
            client.call("session/set_config_option", params).await;
        }
        client
            .call(
                "session/set_config_option",
                json!({"sessionId": id, "configId": "mode", "value": "read-only"}),
            )
            .await
    })
    .await;
    assert_eq!(
        option(&answer["result"]["configOptions"], "mode")["currentValue"],
        "read-only",
        "{answer}"
    );
}

#[tokio::test]
async fn other_options_and_boolean_values_are_refused_naming_the_option() {
    let rig = Rig::new("cfg-other", vec![]);
    let (_, answers) = run(rig.settings("coding"), async |client| {
        let (id, _) = open(client, &rig).await;
        let mut answers = Vec::new();
        for params in [
            json!({"sessionId": id, "configId": "thought_level", "value": "high"}),
            json!({"sessionId": id, "configId": "mode", "type": "boolean", "value": true}),
            json!({"sessionId": id, "value": "ask"}),
        ] {
            answers.push(client.call("session/set_config_option", params).await);
        }
        answers
    })
    .await;
    for answer in &answers {
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
    }
    assert!(
        answers[0]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("thought_level"),
        "{}",
        answers[0]
    );
    assert!(
        answers[1]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("mode"),
        "{}",
        answers[1]
    );
}

#[tokio::test]
async fn an_unknown_session_is_resource_not_found() {
    let rig = Rig::new("cfg-unknown", vec![]);
    let (_, answer) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let params = json!({"sessionId": "nope", "configId": "mode", "value": "ask"});
        client.call("session/set_config_option", params).await
    })
    .await;
    assert_eq!(answer["error"]["code"], -32002, "{answer}");
}

#[tokio::test]
async fn a_chosen_model_rides_the_next_request() {
    let rig = Rig::new("cfg-model", vec![Reply::Text("on the new model")]);
    let (_, (answer, chosen)) = run(rig.settings("coding"), async |client| {
        let (id, opened) = open(client, &rig).await;
        let model = option(&opened["result"]["configOptions"], "model");
        let chosen = model["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["value"].as_str().unwrap().to_owned())
            .find(|value| value != MODEL)
            .expect("a second model");
        let set = client
            .call(
                "session/set_config_option",
                json!({"sessionId": id, "configId": "model", "value": chosen}),
            )
            .await;
        assert_eq!(
            option(&set["result"]["configOptions"], "model")["currentValue"],
            chosen.as_str(),
            "{set}"
        );
        client.call("session/prompt", prompt(&id, "hello")).await;
        (set, chosen)
    })
    .await;
    assert!(answer["result"]["configOptions"].is_array());
    let bodies = rig.provider.bodies();
    let last = bodies.last().expect("a request");
    assert!(last.contains(&format!("\"model\":\"{chosen}\"")), "{last}");
}
