//! Phase models over the protocol, part two: a phase whose endpoint cannot
//! serve, a chosen model kept per phase, and the busy and no-roles cases.

use serde_json::{Value, json};

use super::phase_models_tests::{ROLES, fleet, keys, models_of, open, say};
use super::setup_tests::real;
use super::test_client::run;

#[tokio::test]
async fn a_phase_whose_endpoint_cannot_serve_stays_put_and_says_why() {
    let fleet = fleet(
        "pm-problem",
        "[ai.roles]\nplan = \"nokey\"\nbuild = \"builder\"\n",
    );
    let (_, (notes, view)) = run(real(&fleet.main, &[], &keys()), async |client| {
        let id = open(client, &fleet.main).await;
        client
            .call(
                "session/set_mode",
                json!({"sessionId": id, "modeId": "plan"}),
            )
            .await;
        client.notes_until(2).await;
        let view = client
            .call("_saya/session/phaseModels", json!({"sessionId": id}))
            .await;
        (client.notes_until(0).await.to_vec(), view)
    })
    .await;
    let problem = notes
        .iter()
        .map(|note| &note["params"]["update"]["_meta"]["saya"]["phaseModel"])
        .find(|meta| meta["problem"].is_string())
        .unwrap_or_else(|| panic!("no problem said: {notes:?}"));
    assert!(
        problem["problem"]
            .as_str()
            .unwrap()
            .contains("SAYA_TEST_NEVER_SET_KEY")
    );
    assert_eq!(
        problem["model"], "build-model",
        "the session stays on its model"
    );
    assert_eq!(view["result"]["active"], "plan");
}

#[tokio::test]
async fn a_chosen_model_is_kept_for_that_phase_and_cleared_by_null() {
    let fleet = fleet("pm-choose", ROLES);
    let (_, answers) = run(real(&fleet.main, &[], &keys()), async |client| {
        let id = open(client, &fleet.main).await;
        let set = |phase: &str, profile: Value| json!({"sessionId": id, "phase": phase, "profile": profile});
        let chosen = client.call("_saya/session/setPhaseModel", set("plan", json!("sider"))).await;
        let unusable = client.call("_saya/session/setPhaseModel", set("plan", json!("nokey"))).await;
        let unknown = client.call("_saya/session/setPhaseModel", set("plan", json!("ghost"))).await;
        let phase = client.call("_saya/session/setPhaseModel", set("review", json!("sider"))).await;
        client.call("session/set_mode", json!({"sessionId": id, "modeId": "plan"})).await;
        client.call("session/prompt", say(&id, "plan this")).await;
        let reset = client.call("_saya/session/setPhaseModel", set("plan", Value::Null)).await;
        [chosen, unusable, unknown, phase, reset]
    })
    .await;
    let [chosen, unusable, unknown, phase, reset] = answers;
    assert_eq!(chosen["result"]["plan"]["profile"], "sider", "{chosen}");
    assert_eq!(chosen["result"]["plan"]["overridden"], true);
    assert_eq!(unusable["error"]["code"], -32002, "{unusable}");
    assert!(
        unusable["error"]["message"]
            .as_str()
            .unwrap()
            .contains("SAYA_TEST_NEVER_SET_KEY")
    );
    assert_eq!(unknown["error"]["code"], -32002, "{unknown}");
    assert_eq!(phase["error"]["code"], -32602, "{phase}");
    assert_eq!(
        models_of(&fleet.side),
        ["side-model"],
        "plan mode ran on the chosen endpoint"
    );
    assert!(models_of(&fleet.plan).is_empty());
    assert_eq!(reset["result"]["plan"]["profile"], "planner");
    assert_eq!(reset["result"]["plan"]["overridden"], false);
}

#[tokio::test]
async fn a_phase_choice_is_busy_while_a_turn_runs() {
    let fleet = fleet("pm-busy", ROLES);
    fleet.build.provider.hold_first();
    let (_, busy) = run(real(&fleet.main, &[], &keys()), async |client| {
        let id = open(client, &fleet.main).await;
        client
            .send(json!({"jsonrpc":"2.0","id":100,"method":"session/prompt","params":say(&id, "one")}))
            .await;
        while fleet.build.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let params = json!({"sessionId": id, "phase": "plan", "profile": "sider"});
        let busy = client.call("_saya/session/setPhaseModel", params).await;
        fleet.build.provider.release();
        client.answer().await;
        busy
    })
    .await;
    assert_eq!(busy["error"]["code"], -32001, "{busy}");
}

#[tokio::test]
async fn without_roles_nothing_changes_and_phase_models_still_answers() {
    let fleet = fleet("pm-none", "");
    let (_, answer) = run(real(&fleet.main, &[], &keys()), async |client| {
        let id = open(client, &fleet.main).await;
        client.call("session/prompt", say(&id, "hi")).await;
        client
            .call(
                "session/set_mode",
                json!({"sessionId": id, "modeId": "plan"}),
            )
            .await;
        client.call("session/prompt", say(&id, "plan")).await;
        client
            .call("_saya/session/phaseModels", json!({"sessionId": id}))
            .await
    })
    .await;
    assert_eq!(models_of(&fleet.main), ["main-model", "main-model"]);
    assert_eq!(answer["result"]["plan"]["model"], "main-model");
    assert!(answer["result"].get("side").is_none());
}
