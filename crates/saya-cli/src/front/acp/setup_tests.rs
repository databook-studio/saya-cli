//! `_saya/setup/*` over the wire: what a first-run screen reads and does before
//! any session exists. Keys never appear in an answer; the OS store is never
//! touched (an in-memory one stands in); the config home is the rig's.

use std::collections::BTreeMap;
use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::server::Settings;
use super::test_client::run;

const SECRET: &str = "sk-live-0123456789abcdefghijklmnopqrstuv";

/// The rig's settings with the real configuration loader over its config home
/// and the stated environment, and `keys` as the key store.
pub(super) fn real(rig: &Rig, env: &[(&str, &str)], keys: &Arc<MemoryKeyStore>) -> Settings {
    let mut settings = rig.settings("coding");
    let home = settings.config_home.clone();
    let env: BTreeMap<String, String> = env
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    settings.runtime = Arc::new(move |cwd| {
        crate::load_with_sources(&crate::GlobalOptions::default(), cwd, &home, env.clone())
            .map_err(|error| error.to_string())
    });
    let store: Arc<dyn KeyStore> = Arc::clone(keys) as Arc<dyn KeyStore>;
    settings.keys = store;
    settings
}

async fn status(settings: Settings) -> Value {
    let (_, answer) = run(settings, async |client| {
        client.call("_saya/setup/status", json!({})).await
    })
    .await;
    answer
}

pub(super) fn config(rig: &Rig) -> String {
    std::fs::read_to_string(rig.root.join("config/config.toml")).unwrap_or_default()
}

#[tokio::test]
async fn initialize_advertises_setup_and_hooks_with_their_bounds() {
    let (_, answer) = run(super::test_client::bare_settings(), async |client| {
        client.initialize().await
    })
    .await;
    let saya = &answer["result"]["agentCapabilities"]["_meta"]["saya"];
    assert_eq!(saya["setup"]["probeSeconds"], 20, "{answer}");
    assert_eq!(saya["setup"]["maxPlans"], 4, "{answer}");
    assert_eq!(saya["hooks"]["maxHooks"], 50, "{answer}");
    assert_eq!(saya["hooks"]["maxCommandChars"], 200, "{answer}");
}

#[tokio::test]
async fn status_before_any_setup_says_nothing_is_configured() {
    let rig = Rig::new("setup-first", vec![]);
    let answer = status(real(&rig, &[], &Arc::new(MemoryKeyStore::new()))).await;
    let result = &answer["result"];
    assert_eq!(result["configured"], false, "{answer}");
    assert_eq!(result["keySource"], "none", "{answer}");
    assert!(result.get("provider").is_none(), "{answer}");
    assert!(
        result["problems"][0]
            .as_str()
            .unwrap()
            .contains("no AI provider")
    );
}

#[tokio::test]
async fn status_of_a_keyring_setup_names_the_entry_and_never_the_key() {
    let rig = Rig::new("setup-keyring", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\nprovider = \"anthropic\"\nmodel = \"claude-x\"\napi_key = { keyring = \"mine\" }\n",
    );
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("mine", SECRET).unwrap();
    let answer = status(real(&rig, &[], &keys)).await;
    let result = &answer["result"];
    assert_eq!(result["configured"], true, "{answer}");
    assert_eq!(result["provider"], "anthropic", "{answer}");
    assert_eq!(result["model"], "claude-x", "{answer}");
    assert_eq!(result["endpointHost"], "api.anthropic.com", "{answer}");
    assert_eq!(result["keySource"], "keyring", "{answer}");
    assert_eq!(result["keyName"], "mine", "{answer}");
    assert_eq!(result["problems"], json!([]), "{answer}");
    assert!(!answer.to_string().contains(SECRET), "{answer}");
}

#[tokio::test]
async fn status_reports_a_keyring_entry_that_is_missing_as_a_problem() {
    let rig = Rig::new("setup-missing", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\nprovider = \"anthropic\"\nmodel = \"claude-x\"\napi_key = { keyring = \"mine\" }\n",
    );
    let answer = status(real(&rig, &[], &Arc::new(MemoryKeyStore::new()))).await;
    let result = &answer["result"];
    assert_eq!(result["configured"], false, "{answer}");
    assert_eq!(result["keySource"], "keyring", "{answer}");
    let problems = result["problems"].to_string();
    assert!(
        problems.contains("missing from the OS key store"),
        "{answer}"
    );
}

#[tokio::test]
async fn status_of_an_env_key_names_the_variable_only() {
    let rig = Rig::new("setup-env", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\nprovider = \"openai\"\nmodel = \"m\"\napi_key = { env = \"WORK_KEY\" }\n",
    );
    let env = [("WORK_KEY", SECRET)];
    let answer = status(real(&rig, &env, &Arc::new(MemoryKeyStore::new()))).await;
    let result = &answer["result"];
    assert_eq!(result["configured"], true, "{answer}");
    assert_eq!(result["keySource"], "env", "{answer}");
    assert_eq!(result["keyName"], "WORK_KEY", "{answer}");
    assert!(!answer.to_string().contains(SECRET), "{answer}");
}

#[tokio::test]
async fn status_of_a_file_key_names_no_path() {
    let rig = Rig::new("setup-file", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\nprovider = \"openai\"\nmodel = \"m\"\napi_key = { file = \"/nowhere/secret-key.txt\" }\n",
    );
    let answer = status(real(&rig, &[], &Arc::new(MemoryKeyStore::new()))).await;
    let result = &answer["result"];
    assert_eq!(result["keySource"], "file", "{answer}");
    assert!(result.get("keyName").is_none(), "{answer}");
    assert!(!answer.to_string().contains("secret-key.txt"), "{answer}");
}

#[tokio::test]
async fn status_states_the_address_without_userinfo_or_query() {
    let rig = Rig::new("setup-host", vec![]);
    rig.write_config(
        "config.toml",
        "[ai]\nprovider = \"openai_compatible\"\nmodel = \"m\"\n\
         base_url = \"https://user:hunter2@gw.example.com:8443/v1/path?token=abc\"\n",
    );
    let answer = status(real(&rig, &[], &Arc::new(MemoryKeyStore::new()))).await;
    assert_eq!(
        answer["result"]["endpointHost"], "gw.example.com",
        "{answer}"
    );
    let text = answer.to_string();
    // The port and path are shown, in `baseUrl`, as a profile's are.
    for leaked in ["hunter2", "user:", "token=abc"] {
        assert!(!text.contains(leaked), "{leaked} in {text}");
    }
    assert_eq!(
        answer["result"]["baseUrl"], "https://gw.example.com:8443/v1/path",
        "{answer}"
    );
}

#[tokio::test]
async fn status_of_a_config_that_does_not_load_is_a_problem_not_an_error() {
    let rig = Rig::new("setup-broken", vec![]);
    rig.write_config("config.toml", "[ai\nprovider = ");
    let answer = status(real(&rig, &[], &Arc::new(MemoryKeyStore::new()))).await;
    assert!(answer.get("error").is_none(), "{answer}");
    assert_eq!(answer["result"]["configured"], false, "{answer}");
    assert!(!answer["result"]["problems"][0].as_str().unwrap().is_empty());
}

#[tokio::test]
async fn providers_lists_what_setup_offers_bounded_with_the_cloud_routes() {
    let (_, answer) = run(super::test_client::bare_settings(), async |client| {
        client.call("_saya/setup/providers", json!({})).await
    })
    .await;
    let rows = answer["result"]["providers"].as_array().expect("providers");
    assert!(rows.len() <= 64, "{}", rows.len());
    let find = |id: &str| rows.iter().find(|row| row["id"] == id).cloned();
    let openai = find("openai").expect("openai");
    assert_eq!(openai["keyEnvVar"], "OPENAI_API_KEY");
    assert_eq!(openai["needsBaseUrl"], false);
    assert!(!openai["defaultModel"].as_str().unwrap().is_empty());
    assert!(openai["models"].as_array().unwrap().len() <= 24);
    let ollama = find("ollama").expect("ollama");
    assert!(ollama.get("keyEnvVar").is_none(), "{ollama}");
    let gateway = find("openai_compatible").expect("openai_compatible");
    assert_eq!(gateway["needsBaseUrl"], true);
    for cloud in ["azure", "bedrock", "vertex"] {
        assert!(
            find(cloud).is_some(),
            "{cloud} is offered with its own questions"
        );
    }
    assert!(!answer.to_string().contains("sk-"), "{answer}");
}
