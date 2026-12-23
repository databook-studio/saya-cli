//! The editor-bypass setting over the setup protocol: reported with its layer,
//! and changed through the same plan, review and apply as every other user
//! setting, with a backup of what it replaces.

use std::sync::Arc;

use saya_config::MemoryKeyStore;
use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::setup_tests::{config, real};
use super::super::test_client::{Client, run};

async fn settings(rig: &Rig) -> Value {
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, answer) = run(real(rig, &[], &keys), async |client: &mut Client| {
        client.call("_saya/setup/settings", json!({})).await
    })
    .await;
    answer
}

async fn plan_and_apply(rig: &Rig, params: Value) -> (Value, Value) {
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, both) = run(real(rig, &[], &keys), async |client: &mut Client| {
        let planned = client.call("_saya/setup/plan", params.clone()).await;
        let id = planned["result"]["planId"].clone();
        let applied = client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        (planned, applied)
    })
    .await;
    both
}

#[tokio::test]
async fn settings_reports_the_flag_off_by_default_and_editable() {
    let rig = Rig::new("byp-set-default", vec![]);
    let answer = settings(&rig).await;
    assert_eq!(
        answer["result"]["allowBypassInEditors"],
        json!({"value": false, "layer": "default", "editable": true}),
        "{answer}"
    );
}

#[tokio::test]
async fn settings_reports_the_user_layer_when_the_user_opted_in() {
    let rig = Rig::new("byp-set-user", vec![]);
    rig.write_config(
        "config.toml",
        "[permissions]\nallow_bypass_in_editors = true\n",
    );
    let answer = settings(&rig).await;
    assert_eq!(
        answer["result"]["allowBypassInEditors"],
        json!({"value": true, "layer": "user", "editable": true}),
        "{answer}"
    );
    assert_eq!(
        answer["result"]["values"].as_array().unwrap().len(),
        17,
        "{answer}"
    );
}

#[tokio::test]
async fn a_plan_turns_it_on_after_review_and_commits_through_the_one_flow() {
    let rig = Rig::new("byp-plan-on", vec![]);
    let before =
        "# mine\n[ai]\nprovider = \"openai\"\nmodel = \"m\"\n\n[permissions]\ndeny = [\"rm\"]\n";
    rig.write_config("config.toml", before);
    let params = json!({"settings": {"allowBypassInEditors": true}});
    let (planned, applied) = plan_and_apply(&rig, params).await;
    let rows = planned["result"]["changes"]
        .as_array()
        .unwrap_or_else(|| panic!("{planned}"));
    assert_eq!(
        rows,
        &vec![json!({"path": "permissions.allow_bypass_in_editors", "after": "true"})],
        "{planned}"
    );
    assert!(applied["result"]["written"].is_array(), "{applied}");
    let after = config(&rig);
    assert!(after.contains("allow_bypass_in_editors = true"), "{after}");
    for kept in ["# mine\n", "provider = \"openai\"\n", "deny = [\"rm\"]\n"] {
        assert!(after.contains(kept), "{kept:?} lost in\n{after}");
    }
    let left: Vec<_> = std::fs::read_dir(rig.root.join("config"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        left,
        ["config.toml"],
        "the commit leaves no marker or backup"
    );
}

#[tokio::test]
async fn turning_it_off_states_the_change_and_off_when_off_is_no_change() {
    let rig = Rig::new("byp-plan-off", vec![]);
    rig.write_config(
        "config.toml",
        "[permissions]\nallow_bypass_in_editors = true\n",
    );
    let (planned, _) =
        plan_and_apply(&rig, json!({"settings": {"allowBypassInEditors": false}})).await;
    assert_eq!(
        planned["result"]["changes"],
        json!([{"path": "permissions.allow_bypass_in_editors", "before": "true", "after": "false"}]),
        "{planned}"
    );
    assert!(config(&rig).contains("allow_bypass_in_editors = false"));

    let plain = Rig::new("byp-plan-noop", vec![]);
    plain.write_config(
        "config.toml",
        "[ai]\nprovider = \"openai\"\nmodel = \"m\"\n",
    );
    let (noop, _) =
        plan_and_apply(&plain, json!({"settings": {"allowBypassInEditors": false}})).await;
    assert_eq!(noop["result"]["changes"], json!([]), "{noop}");
}

#[tokio::test]
async fn a_non_boolean_value_is_refused_and_it_mixes_with_ai_settings() {
    let rig = Rig::new("byp-plan-bad", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\nprovider = \"openai\"\nmodel = \"m\"\n",
    );
    let (bad, _) = plan_and_apply(&rig, json!({"settings": {"allowBypassInEditors": "yes"}})).await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
    let (both, applied) = plan_and_apply(
        &rig,
        json!({"settings": {"allowBypassInEditors": true, "ai.temperature": 0.2}}),
    )
    .await;
    let paths: Vec<&str> = both["result"]["changes"]
        .as_array()
        .unwrap_or_else(|| panic!("{both}"))
        .iter()
        .map(|r| r["path"].as_str().unwrap())
        .collect();
    assert!(
        paths.contains(&"ai.temperature") && paths.contains(&"permissions.allow_bypass_in_editors")
    );
    assert!(applied["result"]["written"].is_array(), "{applied}");
    let after = config(&rig);
    assert!(
        after.contains("temperature = 0.2") && after.contains("allow_bypass_in_editors = true")
    );
}

#[tokio::test]
async fn memory_choices_are_reported_and_changed_the_same_way() {
    let rig = Rig::new("choices-plan", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\nprovider = \"openai\"\nmodel = \"m\"\n",
    );
    let answer = settings(&rig).await;
    assert_eq!(
        answer["result"]["memoryChoices"],
        json!({"value": true, "layer": "default", "editable": true}),
        "{answer}"
    );
    let off = json!({"settings": {"memoryChoices": false}});
    let (planned, applied) = plan_and_apply(&rig, off).await;
    assert_eq!(
        planned["result"]["changes"],
        json!([{"path": "memory.choices", "after": "false"}]),
        "{planned}"
    );
    assert!(applied["result"]["written"].is_array(), "{applied}");
    assert!(
        config(&rig).contains("[memory]\nchoices = false"),
        "{}",
        config(&rig)
    );
    let answer = settings(&rig).await;
    assert_eq!(
        answer["result"]["memoryChoices"]["value"], false,
        "{answer}"
    );
    assert_eq!(
        answer["result"]["memoryChoices"]["layer"], "user",
        "{answer}"
    );
}
