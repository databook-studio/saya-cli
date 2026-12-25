//! `_saya/setup/providers` v2: the catalogue with groups, kinds, defaults,
//! what is already connected, and the cloud questions.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::super::fixture::Rig;
use super::super::setup_tests::real;
use super::super::test_client::run;

async fn rows(rig: &Rig, env: &[(&str, &str)], keys: &Arc<MemoryKeyStore>) -> Vec<Value> {
    let (_, answer) = run(real(rig, env, keys), async |client| {
        client.call("_saya/setup/providers", json!({})).await
    })
    .await;
    answer["result"]["providers"].as_array().unwrap().clone()
}

fn row<'a>(rows: &'a [Value], id: &str) -> &'a Value {
    rows.iter()
        .find(|row| row["id"] == id)
        .unwrap_or_else(|| panic!("{id} listed"))
}

#[tokio::test]
async fn every_provider_has_a_group_a_kind_and_a_connection() {
    let rig = Rig::new("cat-shape", vec![]);
    let rows = rows(&rig, &[], &Arc::new(MemoryKeyStore::new())).await;
    assert!(rows.len() <= 64 && rows.len() > 15, "{}", rows.len());
    for row in &rows {
        assert!(row["group"].is_string() && row["kind"].is_string(), "{row}");
        assert!(row["keyOptional"].is_boolean(), "{row}");
        for flag in ["active", "keyStored", "envKey"] {
            assert!(row["connection"][flag].is_boolean(), "{row}");
        }
    }
    let popular: Vec<&str> = rows
        .iter()
        .filter(|row| row["group"] == "popular")
        .filter_map(|row| row["id"].as_str())
        .collect();
    for id in ["openai", "anthropic", "gemini", "openrouter", "ollama"] {
        assert!(popular.contains(&id), "{id} in {popular:?}");
    }
    assert_eq!(popular.len(), 5);
    assert_eq!(row(&rows, "groq")["group"], "hosted");
    assert_eq!(row(&rows, "openai")["kind"], "key");
    assert_eq!(row(&rows, "openai")["keyOptional"], false);
    assert_eq!(row(&rows, "ollama")["kind"], "local");
    assert_eq!(row(&rows, "ollama")["keyOptional"], true);
    assert_eq!(
        row(&rows, "ollama")["defaultBaseUrl"],
        "http://localhost:11434"
    );
    let custom = row(&rows, "openai_compatible");
    assert_eq!(
        (&custom["group"], &custom["kind"]),
        (&json!("custom"), &json!("compatible"))
    );
    assert_eq!(custom["needsBaseUrl"], true);
    assert!(
        row(&rows, "groq")["defaultBaseUrl"]
            .as_str()
            .unwrap()
            .starts_with("https://")
    );
}

#[tokio::test]
async fn every_provider_with_a_fixed_address_states_it() {
    let rig = Rig::new("catalog-addresses", vec![]);
    let rows = rows(&rig, &[], &Arc::new(MemoryKeyStore::new())).await;
    // Their address is the person's own, or follows from a region.
    let without = ["openai_compatible", "azure", "bedrock", "vertex"];
    for row in &rows {
        let id = row["id"].as_str().unwrap();
        let stated = row.get("defaultBaseUrl").and_then(Value::as_str);
        assert_eq!(stated.is_none(), without.contains(&id), "{id}: {stated:?}");
    }
    let stated = |id: &str| row(&rows, id)["defaultBaseUrl"].clone();
    assert_eq!(stated("openai"), "https://api.openai.com/v1");
    assert_eq!(stated("anthropic"), "https://api.anthropic.com/v1");
    assert_eq!(stated("ollama"), "http://localhost:11434");
}

#[tokio::test]
async fn the_cloud_routes_are_listed_with_their_questions() {
    let rig = Rig::new("cat-cloud", vec![]);
    let rows = rows(&rig, &[], &Arc::new(MemoryKeyStore::new())).await;
    for (id, required) in [
        ("azure", vec!["baseUrl"]),
        ("bedrock", vec!["region"]),
        ("vertex", vec!["project", "location"]),
    ] {
        let cloud = row(&rows, id);
        assert_eq!(
            (&cloud["group"], &cloud["kind"]),
            (&json!("cloud"), &json!("cloud"))
        );
        let fields = cloud["cloud"]["fields"]
            .as_array()
            .unwrap_or_else(|| panic!("{id}"));
        let needed: Vec<&str> = fields
            .iter()
            .filter(|f| f["required"] == true)
            .filter_map(|f| f["key"].as_str())
            .collect();
        assert_eq!(needed, required, "{id}");
        assert!(fields.iter().all(|f| f["label"].is_string()), "{id}");
    }
    assert!(row(&rows, "openai").get("cloud").is_none());
}

#[tokio::test]
async fn connection_says_what_is_stored_set_and_active_without_a_value() {
    let rig = Rig::new("cat-conn", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\nprovider = \"anthropic\"\nmodel = \"m\"\n",
    );
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("openai", "tkey-0123abcd").unwrap();
    let env = [("GROQ_API_KEY", "tkey-98zyx"), ("XAI_API_KEY", "")];
    let rows = rows(&rig, &env, &keys).await;
    let flags = |id: &str| {
        let c = &row(&rows, id)["connection"];
        (
            c["active"] == true,
            c["keyStored"] == true,
            c["envKey"] == true,
        )
    };
    assert_eq!(flags("anthropic"), (true, false, false));
    assert_eq!(flags("openai"), (false, true, false));
    assert_eq!(flags("groq"), (false, false, true));
    assert_eq!(
        flags("xai"),
        (false, false, false),
        "an empty variable is not set"
    );
    let text = serde_json::to_string(&rows).unwrap();
    assert!(!text.contains("tkey-"), "no key text crosses");
}

#[tokio::test]
async fn setup_is_advertised_as_version_three() {
    let (_, answer) = run(super::super::test_client::bare_settings(), async |client| {
        client.initialize().await
    })
    .await;
    let setup = &answer["result"]["agentCapabilities"]["_meta"]["saya"]["setup"];
    assert_eq!(setup["version"], 3, "{answer}");
}
