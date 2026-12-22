//! `_saya/setup/profiles` and `_saya/setup/plan` for the review, fallback and
//! escalate roles and the `[ai.review]` / `[ai.escalation]` settings (7b).

use std::sync::Arc;

use saya_config::MemoryKeyStore;
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::{config, real};
use super::test_client::{Client, run};

const POOL: &str = "[ai]\nprovider = \"ollama\"\nmodel = \"main\"\n\n\
[[ai.endpoints]]\nname = \"reviewer\"\nprovider = \"ollama\"\nmodel = \"r\"\n\n\
[[ai.endpoints]]\nname = \"backup\"\nprovider = \"ollama\"\nmodel = \"b\"\n\n\
[[ai.endpoints]]\nname = \"strong\"\nprovider = \"ollama\"\nmodel = \"s\"\n\n\
[ai.roles]\nreview = \"reviewer\"\nescalate = \"strong\"\nfallback = [\"backup\"]\n\n\
[ai.review]\nauto = \"after_changes\"\n\n[ai.escalation]\nwhen = \"auto\"\n";

async fn profiles(rig: &Rig) -> Value {
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, answer) = run(real(rig, &[], &keys), async |client: &mut Client| {
        client.call("_saya/setup/profiles", json!({})).await
    })
    .await;
    answer
}

async fn plan_apply(rig: &Rig, params: Value) -> (Value, Option<Value>) {
    let keys = Arc::new(MemoryKeyStore::new());
    let (_, both) = run(real(rig, &[], &keys), async |client: &mut Client| {
        let planned = client.call("_saya/setup/plan", params.clone()).await;
        if planned.get("error").is_some() {
            return (planned, None);
        }
        let id = planned["result"]["planId"].clone();
        let applied = client
            .call("_saya/setup/apply", json!({"planId": id}))
            .await;
        (planned, Some(applied))
    })
    .await;
    both
}

fn pool_rig(name: &str, body: &str) -> Rig {
    let rig = Rig::new(name, vec![]);
    rig.write_config("config.toml", body);
    rig
}

#[tokio::test]
async fn profiles_lists_review_escalate_fallback_and_the_two_settings() {
    let rig = pool_rig("r7b-list", POOL);
    let answer = profiles(&rig).await;
    let roles = &answer["result"]["roles"];
    assert_eq!(
        roles["review"],
        json!({"profile": "reviewer", "layer": "user", "editable": true}),
        "{answer}"
    );
    assert_eq!(roles["escalate"]["profile"], "strong");
    assert_eq!(
        roles["fallback"],
        json!({"profiles": ["backup"], "layer": "user", "editable": true})
    );
    assert_eq!(
        answer["result"]["review"],
        json!({"auto": "after_changes", "layer": "user", "editable": true})
    );
    assert_eq!(
        answer["result"]["escalation"],
        json!({"when": "auto", "layer": "user", "editable": true})
    );
}

#[tokio::test]
async fn profiles_without_the_new_settings_says_their_defaults() {
    let body = POOL.split("[ai.roles]").next().unwrap().to_owned();
    let rig = pool_rig("r7b-default", &body);
    let answer = profiles(&rig).await;
    assert!(
        answer["result"]["roles"].get("fallback").is_none(),
        "{answer}"
    );
    assert_eq!(answer["result"]["review"]["auto"], "off");
    assert_eq!(answer["result"]["escalation"]["when"], "off");
}

#[tokio::test]
async fn a_plan_sets_the_new_roles_and_settings_and_keeps_the_rest() {
    let body = POOL.split("[ai.roles]").next().unwrap().to_owned();
    let rig = pool_rig(
        "r7b-plan",
        &format!("# mine\n{body}\n[limits]\nsession_cost_usd = 3\n"),
    );
    let params = json!({"roles": {"review": "reviewer", "escalate": "strong",
        "fallback": ["backup", "strong"]},
        "review": {"auto": "after_changes"}, "escalation": {"when": "ask"}});
    let (planned, applied) = plan_apply(&rig, params).await;
    let paths: Vec<String> = planned["result"]["changes"]
        .as_array()
        .unwrap_or_else(|| panic!("{planned}"))
        .iter()
        .map(|row| row["path"].as_str().unwrap().to_owned())
        .collect();
    for wanted in [
        "ai.roles.review",
        "ai.roles.escalate",
        "ai.roles.fallback",
        "ai.review.auto",
        "ai.escalation.when",
    ] {
        assert!(
            paths.iter().any(|path| path == wanted),
            "{wanted} in {paths:?}"
        );
    }
    assert!(applied.expect("applied")["result"]["written"].is_array());
    let text = config(&rig);
    assert!(text.starts_with("# mine\n"), "{text}");
    assert!(text.contains("[limits]\nsession_cost_usd = 3"), "{text}");
    let listed = profiles(&rig).await;
    assert_eq!(
        listed["result"]["roles"]["fallback"]["profiles"],
        json!(["backup", "strong"])
    );
    assert_eq!(listed["result"]["review"]["auto"], "after_changes");
    assert_eq!(listed["result"]["escalation"]["when"], "ask");
}

#[tokio::test]
async fn null_clears_a_role_and_an_empty_or_null_fallback_clears_the_chain() {
    let rig = pool_rig("r7b-clear", POOL);
    let params = json!({"roles": {"review": null, "escalate": null, "fallback": null}});
    let (_, applied) = plan_apply(&rig, params).await;
    assert!(applied.expect("applied").get("error").is_none());
    let listed = profiles(&rig).await;
    let roles = &listed["result"]["roles"];
    assert!(
        roles.get("review").is_none() && roles.get("escalate").is_none(),
        "{listed}"
    );
    assert!(roles.get("fallback").is_none(), "{listed}");
}

#[tokio::test]
async fn a_plan_refuses_what_the_config_would_refuse_and_says_why() {
    let rig = pool_rig("r7b-refuse", POOL);
    let cases = [
        (
            json!({"roles": {"fallback": ["a", "b", "c", "d", "e"]}}),
            "at most 4",
        ),
        (json!({"roles": {"fallback": ["ghost"]}}), "ghost"),
        (json!({"roles": {"review": "ghost"}}), "ghost"),
        (
            json!({"roles": {"fallback": "backup"}}),
            "list of profile names",
        ),
        (json!({"review": {"auto": "always"}}), "review.auto"),
        (
            json!({"escalation": {"when": "sometimes"}}),
            "escalation.when",
        ),
        (json!({"profiles": {"remove": ["backup"]}}), "fallback"),
    ];
    for (params, why) in cases {
        let (planned, _) = plan_apply(&rig, params.clone()).await;
        let message = planned["error"]["message"].as_str().unwrap_or_default();
        assert!(message.contains(why), "{params} -> {planned}");
    }
}
