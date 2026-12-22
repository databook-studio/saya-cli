//! A profile's `baseUrl` as `_saya/setup/profiles` shows it (scheme, host,
//! port and path only) and as a v3 plan keeps it when it is sent back unchanged.

use std::sync::Arc;

use saya_config::MemoryKeyStore;
use serde_json::json;

use super::fixture::Rig;
use super::setup_profiles_tests::{POOL, plan_apply, profiles};
use super::setup_tests::config;

#[tokio::test]
async fn a_profile_shows_its_base_url_without_userinfo_query_or_fragment() {
    let rig = Rig::new("prof-url", vec![]);
    let pool = POOL.replace(
        "https://user:secret@gw.example.com/v1",
        "https://user:secret@gw.example.com:8443/v1?token=abc123#frag",
    );
    rig.write_config("config.toml", &pool);
    let answer = profiles(&rig, &Arc::new(MemoryKeyStore::new())).await;
    let rows = answer["result"]["profiles"].as_array().expect("profiles");
    let by = |name: &str| rows.iter().find(|row| row["name"] == name).expect("row");
    assert_eq!(by("fast")["baseUrl"], "https://gw.example.com:8443/v1");
    assert_eq!(by("fast")["endpointHost"], "gw.example.com:8443");
    assert!(
        by("planner").get("baseUrl").is_none(),
        "none stated, none shown"
    );
    let wire = answer.to_string();
    for leaked in ["secret", "user:", "abc123", "frag"] {
        assert!(!wire.contains(leaked), "{leaked} leaked: {wire}");
    }
}

#[tokio::test]
async fn an_upsert_sending_the_shown_base_url_back_keeps_the_stored_one() {
    let rig = Rig::new("prof-url-keep", vec![]);
    let stored = "https://gw.example.com/v1?api-version=2024-06-01";
    rig.write_config(
        "config.toml",
        &format!(
            "[ai]\nprovider = \"openai_compatible\"\nmodel = \"main\"\n\n\
             [[ai.endpoints]]\nname = \"fast\"\nprovider = \"openai_compatible\"\nmodel = \"tiny\"\n\
             base_url = \"{stored}\"\napi_key = {{ env = \"SAYA_TEST_NEVER_SET_KEY\" }}\n"
        ),
    );
    let edit = |base: &str| {
        json!({"profiles": {"upsert": [{"name": "fast", "provider": "openai_compatible",
            "model": "bigger", "baseUrl": base, "keyName": "gw"}]}})
    };
    let (_, applied) = plan_apply(&rig, edit("https://gw.example.com/v1")).await;
    assert!(applied.expect("applied").get("error").is_none());
    let text = config(&rig);
    assert!(text.contains(stored), "the stored address is kept: {text}");
    assert!(text.contains("model = \"bigger\""), "{text}");

    let (_, applied) = plan_apply(&rig, edit("https://other.example.com/v2")).await;
    assert!(applied.expect("applied").get("error").is_none());
    let text = config(&rig);
    assert!(
        text.contains("https://other.example.com/v2") && !text.contains("api-version"),
        "{text}"
    );
}
