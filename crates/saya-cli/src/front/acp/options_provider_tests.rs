//! The `provider` config option: which providers a session may switch to,
//! the switch itself, and that it is never written to the configuration.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::{config, real};
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;

fn option<'a>(options: &'a Value, id: &str) -> &'a Value {
    options
        .as_array()
        .and_then(|all| all.iter().find(|option| option["id"] == id))
        .unwrap_or_else(|| panic!("no option {id}: {options}"))
}

fn values(option: &Value) -> Vec<&str> {
    option["options"]
        .as_array()
        .unwrap_or_else(|| panic!("{option}"))
        .iter()
        .map(|row| row["value"].as_str().unwrap())
        .collect()
}

fn stored(names: &[&str]) -> Arc<MemoryKeyStore> {
    let keys = Arc::new(MemoryKeyStore::new());
    for name in names {
        keys.set(name, "tkey-31415926").unwrap();
    }
    keys
}

async fn open(client: &mut Client, rig: &Rig) -> (String, Value) {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    (
        opened["result"]["sessionId"].as_str().unwrap().to_owned(),
        opened,
    )
}

fn set(id: &str, value: &str) -> Value {
    json!({"sessionId": id, "configId": "provider", "value": value})
}

#[tokio::test]
async fn a_new_session_offers_the_providers_it_can_use() {
    let rig = Rig::new("prov-offer", vec![]);
    let keys = stored(&["anthropic"]);
    let (_, (_, opened)) = run(
        real(&rig, &[("GROQ_API_KEY", "x")], &keys),
        async |client| open(client, &rig).await,
    )
    .await;
    let provider = option(&opened["result"]["configOptions"], "provider");
    assert_eq!(provider["type"], "select", "{provider}");
    assert_eq!(provider["category"], "model", "{provider}");
    let offered = values(provider);
    for want in ["anthropic", "groq"] {
        assert!(offered.contains(&want), "{want} in {offered:?}");
    }
    for not in ["gemini", "openai_compatible", "azure", "bedrock"] {
        assert!(!offered.contains(&not), "{not} in {offered:?}");
    }
    assert!(
        offered.contains(&provider["currentValue"].as_str().unwrap()),
        "{provider}"
    );
}

#[tokio::test]
async fn setting_the_provider_restates_the_model_option_and_writes_nothing() {
    let rig = Rig::new("prov-set", vec![]);
    let keys = stored(&["anthropic"]);
    let (_, (answer, notes)) = run(real(&rig, &[], &keys), async |client| {
        let (id, _) = open(client, &rig).await;
        let answer = client
            .call("session/set_config_option", set(&id, "anthropic"))
            .await;
        client.notes_until(2).await;
        (answer, client.notes.clone())
    })
    .await;
    let options = &answer["result"]["configOptions"];
    assert_eq!(
        option(options, "provider")["currentValue"],
        "anthropic",
        "{answer}"
    );
    let model = option(options, "model");
    let default = saya_config::default_model(saya_config::AiProvider::Anthropic);
    assert_eq!(model["currentValue"], default, "{answer}");
    assert!(values(model).contains(&default), "{model}");
    assert!(
        notes
            .iter()
            .any(|n| n["params"]["update"]["sessionUpdate"] == "config_option_update"),
        "{notes:?}"
    );
    assert_eq!(config(&rig), "", "a session switch is never written");
}

#[tokio::test]
async fn a_provider_the_session_cannot_use_is_invalid_params() {
    let rig = Rig::new("prov-bad", vec![]);
    let keys = stored(&["anthropic"]);
    let (_, answers) = run(real(&rig, &[], &keys), async |client| {
        let (id, _) = open(client, &rig).await;
        let mut answers = Vec::new();
        for value in ["gemini", "openai_compatible", "no-such-provider", "azure"] {
            answers.push(
                client
                    .call("session/set_config_option", set(&id, value))
                    .await,
            );
        }
        answers
    })
    .await;
    for answer in answers {
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
    }
}

#[tokio::test]
async fn the_provider_cannot_change_while_a_turn_runs() {
    let rig = Rig::new("prov-busy", vec![Reply::Text("done")]);
    rig.provider.hold_first();
    let mut settings = rig.settings("coding");
    settings.keys = stored(&["anthropic"]);
    let (_, (busy, first)) = run(settings, async |client| {
        let (id, _) = open(client, &rig).await;
        let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "one"}]});
        client
            .send(json!({"jsonrpc":"2.0","id":100,"method":"session/prompt","params":prompt}))
            .await;
        while rig.provider.arrived() == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let busy = client
            .call("session/set_config_option", set(&id, "anthropic"))
            .await;
        rig.provider.release();
        (busy, client.answer().await)
    })
    .await;
    assert_eq!(busy["error"]["code"], -32001, "{busy}");
    assert_eq!(first["result"]["stopReason"], "end_turn", "{first}");
}

#[tokio::test]
async fn a_loaded_session_offers_the_provider_option_too() {
    let rig = Rig::new("prov-load", vec![Reply::Text("first")]);
    let settings = || {
        let mut settings = rig.settings("coding");
        settings.keys = stored(&["anthropic"]);
        settings
    };
    let (_, id) = run(settings(), async |client| {
        let (id, _) = open(client, &rig).await;
        let prompt = json!({"sessionId": id, "prompt": [{"type": "text", "text": "hi"}]});
        client.call("session/prompt", prompt).await;
        id
    })
    .await;
    let (_, loaded) = run(settings(), async |client| {
        client.initialize().await;
        let load = json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []});
        client.call("session/load", load).await
    })
    .await;
    let provider = option(&loaded["result"]["configOptions"], "provider");
    assert!(values(provider).contains(&"anthropic"), "{loaded}");
}
