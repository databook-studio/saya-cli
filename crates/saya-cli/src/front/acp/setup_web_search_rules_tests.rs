//! The search key goes only where the person was told: the plan's answer states
//! the host, the reach and whose key it is, and another key or another address
//! for the fixed-address service takes an explicit choice.

use std::sync::Arc;

use saya_config::{KeyStore, MemoryKeyStore};
use serde_json::{Value, json};

use super::fixture::Rig;
use super::setup_tests::{config, real};
use super::test_client::{Client, run};

const PLAN: &str = "_saya/setup/plan";
const OWN: &str = "[web_search]\nprovider = \"brave\"\n\
    endpoint = \"https://api.search.brave.com/res/v1/web/search\"\n\
    api_key = { keyring = \"web_search.brave\" }\n";

async fn planned(label: &str, before: &str, search: Value) -> (Value, String) {
    let rig = Rig::new(label, vec![]);
    rig.write_config("config.toml", before);
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("web_search.brave", "stored-value-never-shown")
        .unwrap();
    let (_, answer) = run(real(&rig, &[], &keys), async |client: &mut Client| {
        client.call(PLAN, json!({"webSearch": search})).await
    })
    .await;
    assert!(!answer.to_string().contains("never-shown"), "{answer}");
    (answer, config(&rig))
}

fn refused(answer: &Value, words: &str) {
    let said = answer["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains(words), "{words}: {answer}");
}

#[tokio::test]
async fn a_key_that_is_not_the_search_keys_takes_a_choice_at_any_address() {
    let provider_key = json!({"provider": "brave", "keyName": "openai"});
    let (answer, _) = planned("web-key-foreign", "", provider_key).await;
    refused(&answer, "not stored for it");
    let chosen = json!({"provider": "brave", "keyName": "openai", "chosen": true});
    let (answer, _) = planned("web-key-chosen", "", chosen).await;
    let stated = &answer["result"]["webSearch"];
    assert_eq!(stated["key"]["ownKey"], false, "{answer}");
    assert_eq!(stated["key"]["name"], "openai", "{answer}");
    // A saved key of another name is judged too, though the plan names none.
    let saved = OWN.replace("web_search.brave", "openai");
    let (answer, _) = planned("web-key-saved", &saved, json!({"provider": "brave"})).await;
    refused(&answer, "not stored for it");
}

#[tokio::test]
async fn the_fixed_address_service_takes_a_choice_for_another_address() {
    let other = "https://search.example.com/s";
    let moved = json!({"provider": "brave", "endpoint": other});
    let (answer, after) = planned("web-fixed", OWN, moved).await;
    refused(&answer, "endpointChosen");
    assert_eq!(after, OWN, "nothing was written");
    let chosen = json!({"provider": "brave", "endpoint": other, "endpointChosen": true});
    let (answer, _) = planned("web-fixed-chosen", OWN, chosen).await;
    let stated = &answer["result"]["webSearch"];
    assert_eq!(stated["host"], "search.example.com", "{answer}");
    assert_eq!(stated["reach"], "internet", "{answer}");
    // Only the key changes, and the saved address is not the service's own.
    let saved = OWN.replace(
        "api.search.brave.com/res/v1/web/search",
        "search.example.com/s",
    );
    let rekeyed = json!({"provider": "brave", "keyName": "web_search.other"});
    let (answer, _) = planned("web-rekey", &saved, rekeyed).await;
    refused(&answer, "endpointChosen");
}

#[tokio::test]
async fn the_answer_states_the_host_the_reach_and_whose_key() {
    let brave = json!({"provider": "brave", "keyName": "web_search.brave"});
    let (answer, _) = planned("web-stated", "", brave).await;
    assert_eq!(
        answer["result"]["webSearch"],
        json!({
            "provider": "brave",
            "endpoint": "https://api.search.brave.com/res/v1/web/search",
            "host": "api.search.brave.com",
            "reach": "internet",
            "key": {"kind": "keyring", "name": "web_search.brave",
                    "ownKey": true, "resolves": true},
        })
    );
    let home = json!({"provider": "searxng", "endpoint": "https://search.local:8443/s"});
    let (answer, _) = planned("web-stated-home", "", home).await;
    let stated = &answer["result"]["webSearch"];
    assert_eq!(stated["host"], "search.local:8443", "{answer}");
    assert_eq!(stated["reach"], "local-network", "{answer}");
    let (answer, _) = planned("web-stated-gone", OWN, json!({"remove": true})).await;
    assert_eq!(
        answer["result"]["webSearch"],
        json!({"remove": true}),
        "{answer}"
    );
}

#[tokio::test]
async fn an_address_that_cannot_be_stated_whole_is_refused() {
    for (at, endpoint) in ["https://s.example.com/s?k=1", "https://s.example.com/s#k"]
        .into_iter()
        .enumerate()
    {
        let search = json!({"provider": "searxng", "endpoint": endpoint});
        let (answer, _) = planned(&format!("web-query-{at}"), "", search).await;
        refused(&answer, "query or fragment");
    }
}
