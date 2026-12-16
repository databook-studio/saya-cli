//! The `profile` config option: the usable configured profiles, the one
//! serving the active phase, and the choice as the per-chat phase override.

use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::setup_tests::real;
use super::super::test_client::{Client, run};
use super::phase_models_tests::{ROLES, fleet_with, keys, models_of, open, say};
use crate::commands::coding::parent_turn_provider::Reply;

fn option<'a>(options: &'a Value, id: &str) -> Option<&'a Value> {
    options.as_array()?.iter().find(|option| option["id"] == id)
}

fn values(option: &Value) -> Vec<String> {
    let rows = option["options"]
        .as_array()
        .unwrap_or_else(|| panic!("{option}"));
    rows.iter()
        .map(|row| row["value"].as_str().unwrap().to_owned())
        .collect()
}

async fn set(client: &mut Client, id: &str, value: &str) -> Value {
    let params = json!({"sessionId": id, "configId": "profile", "value": value});
    client.call("session/set_config_option", params).await
}

async fn options(client: &mut Client, id: &str) -> Value {
    let params = json!({"sessionId": id, "configId": "mode", "value": "ask"});
    client.call("session/set_config_option", params).await["result"]["configOptions"].clone()
}

#[tokio::test]
async fn usable_profiles_are_offered_with_the_active_phase_one_current() {
    let fleet = fleet_with("prof-offer", ROLES, [vec![], vec![], vec![]]);
    let (_, shown) = run(real(&fleet.main, &[], &keys()), async |client| {
        let id = open(client, &fleet.main).await;
        options(client, &id).await
    })
    .await;
    let profile = option(&shown, "profile").unwrap_or_else(|| panic!("{shown}"));
    assert_eq!(profile["category"], "model");
    assert_eq!(profile["type"], "select");
    assert_eq!(profile["currentValue"], "builder", "{profile}");
    let offered = values(profile);
    for name in ["planner", "builder", "sider"] {
        assert!(offered.contains(&name.to_owned()), "{offered:?}");
    }
    assert!(
        !offered.contains(&"nokey".to_owned()),
        "a keyless profile is unusable: {offered:?}"
    );
    assert!(!offered.contains(&"orchestrator".to_owned()), "{offered:?}");
}

#[tokio::test]
async fn no_profile_option_without_a_declared_profile() {
    let rig = Rig::new("prof-none", vec![]);
    let (_, shown) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        options(client, &id).await
    })
    .await;
    assert!(option(&shown, "profile").is_none(), "{shown}");
}

#[tokio::test]
async fn choosing_a_profile_overrides_the_active_phase_and_says_so() {
    let fleet = fleet_with(
        "prof-set",
        ROLES,
        [vec![], vec![Reply::Text("planned")], vec![]],
    );
    let (_, (answer, notes, refused)) = run(real(&fleet.main, &[], &keys()), async |client| {
        let id = open(client, &fleet.main).await;
        let answer = set(client, &id, "planner").await;
        client.notes_until(2).await;
        client.call("session/prompt", say(&id, "go")).await;
        let refused = set(client, &id, "nokey").await;
        (answer, client.notes.clone(), refused)
    })
    .await;
    let shown = &answer["result"]["configOptions"];
    assert_eq!(
        option(shown, "profile").unwrap()["currentValue"],
        "planner",
        "{answer}"
    );
    assert_eq!(
        option(shown, "model").unwrap()["currentValue"],
        "plan-model",
        "{answer}"
    );
    let said = notes.iter().any(|n| {
        let model = &n["params"]["update"]["_meta"]["saya"]["phaseModel"];
        model["reason"] == "override" && model["profile"] == "planner"
    });
    assert!(said, "{notes:?}");
    assert_eq!(models_of(&fleet.build), Vec::<String>::new());
    assert_eq!(models_of(&fleet.plan), ["plan-model"]);
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
}
