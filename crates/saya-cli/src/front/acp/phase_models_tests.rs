//! Models per phase over the protocol: which endpoint answers in plan, in
//! build and for side requests, the per-chat choices, and what a switch says.
//! Each phase is a scripted provider on its own loopback endpoint, so a test
//! sees which one a request reached.

use std::sync::Arc;

use saya_config::MemoryKeyStore;
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::real;
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

/// One fake endpoint per role, and the config naming them.
pub(super) struct Fleet {
    pub(super) main: Rig,
    pub(super) plan: Rig,
    pub(super) build: Rig,
    pub(super) side: Rig,
}

pub(super) fn fleet(label: &str, roles: &str) -> Fleet {
    fleet_with(label, roles, [vec![], vec![], vec![]])
}

/// [`fleet`] with scripts for the plan, build and side endpoints.
pub(super) fn fleet_with(label: &str, roles: &str, scripts: [Vec<Reply>; 3]) -> Fleet {
    let rig = |name: &str, script: Vec<Reply>| Rig::new(&format!("{label}-{name}"), script);
    let [plan, build, side] = scripts;
    let fleet = Fleet {
        main: rig("main", vec![]),
        plan: rig("plan", plan),
        build: rig("build", build),
        side: rig("side", side),
    };
    let pool = |name: &str, model: &str, rig: &Rig| {
        format!(
            "[[ai.endpoints]]\nname = \"{name}\"\nprovider = \"openai_compatible\"\n\
             model = \"{model}\"\nbase_url = \"{}\"\n\n",
            rig.provider.endpoint
        )
    };
    let text = format!(
        "[ai]\nprovider = \"openai_compatible\"\nmodel = \"main-model\"\nbase_url = \"{}\"\nretry_delays_ms = [1, 1, 1]\n\n{}{}{}\
         [[ai.endpoints]]\nname = \"nokey\"\nprovider = \"anthropic\"\nmodel = \"m\"\n\
         api_key = {{ env = \"SAYA_TEST_NEVER_SET_KEY\" }}\n\n{roles}",
        fleet.main.provider.endpoint,
        pool("planner", "plan-model", &fleet.plan),
        pool("builder", "build-model", &fleet.build),
        pool("sider", "side-model", &fleet.side),
    );
    fleet.main.write_config("config.toml", &text);
    fleet
}

pub(super) const ROLES: &str =
    "[ai.roles]\nplan = \"planner\"\nbuild = \"builder\"\nside = \"sider\"\n";

pub(super) async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"]
        .as_str()
        .expect("a session")
        .to_owned()
}

pub(super) fn say(id: &str, text: &str) -> Value {
    json!({"sessionId": id, "prompt": [{"type": "text", "text": text}]})
}

pub(super) fn models_of(rig: &Rig) -> Vec<String> {
    rig.provider
        .bodies()
        .iter()
        .filter_map(|body| serde_json::from_str::<Value>(body).ok())
        .filter_map(|body| body["model"].as_str().map(str::to_owned))
        .collect()
}

pub(super) fn keys() -> Arc<MemoryKeyStore> {
    Arc::new(MemoryKeyStore::new())
}

#[tokio::test]
async fn the_capability_is_advertised() {
    let (_, answer) = run(super::test_client::bare_settings(), async |client| {
        client.initialize().await
    })
    .await;
    let caps = &answer["result"]["agentCapabilities"]["_meta"]["saya"];
    assert_eq!(caps["phaseModels"], json!({"version": 2}), "{answer}");
}

#[tokio::test]
async fn phase_models_reports_each_phase_and_the_side_role() {
    let fleet = fleet("pm-report", ROLES);
    let (_, answer) = run(real(&fleet.main, &[], &keys()), async |client| {
        let id = open(client, &fleet.main).await;
        client
            .call("_saya/session/phaseModels", json!({"sessionId": id}))
            .await
    })
    .await;
    let result = &answer["result"];
    assert_eq!(result["active"], "build", "{answer}");
    assert_eq!(
        result["plan"],
        json!({"profile": "planner", "provider": "openai_compatible", "model": "plan-model", "overridden": false})
    );
    assert_eq!(result["build"]["profile"], "builder");
    assert_eq!(result["build"]["model"], "build-model");
    assert_eq!(result["side"]["profile"], "sider");
}

#[tokio::test]
async fn plan_build_and_side_requests_reach_their_own_endpoints() {
    let fleet = fleet("pm-route", ROLES);
    let (_, notes) = run(real(&fleet.main, &[], &keys()), async |client| {
        let id = open(client, &fleet.main).await;
        client.call("session/prompt", say(&id, "one")).await;
        client
            .call(
                "session/set_mode",
                json!({"sessionId": id, "modeId": "plan"}),
            )
            .await;
        client.call("session/prompt", say(&id, "two")).await;
        client
            .call(
                "session/set_mode",
                json!({"sessionId": id, "modeId": "ask"}),
            )
            .await;
        for text in ["three", "four", "five"] {
            client.call("session/prompt", say(&id, text)).await;
        }
        let compacted = client.call("session/prompt", say(&id, "/compact")).await;
        assert!(compacted.get("error").is_none(), "{compacted}");
        client.notes_until(0).await.to_vec()
    })
    .await;
    assert_eq!(
        models_of(&fleet.build),
        ["build-model"; 4],
        "build answered 1, 3, 4, 5"
    );
    assert_eq!(
        models_of(&fleet.plan),
        ["plan-model"],
        "plan answered the plan-mode prompt"
    );
    assert_eq!(
        models_of(&fleet.side),
        ["side-model"],
        "the summary went to the side endpoint"
    );
    assert!(
        models_of(&fleet.main).is_empty(),
        "[ai] itself answered nothing"
    );
    let seen = |phase: &str| {
        notes.iter().any(|note| {
            let update = &note["params"]["update"];
            update["sessionUpdate"] == "session_info_update"
                && update["_meta"]["saya"]["phaseModel"]["phase"] == phase
                && update["_meta"]["saya"]["phaseModel"]["model"]
                    == if phase == "plan" {
                        "plan-model"
                    } else {
                        "build-model"
                    }
        })
    };
    assert!(seen("plan") && seen("build"), "each switch said: {notes:?}");
}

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
