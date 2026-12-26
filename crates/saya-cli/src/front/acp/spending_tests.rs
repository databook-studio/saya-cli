//! Spending over the protocol: what a host reads, what a prompt at a limit
//! answers, that a raise lets the chat go on, and what a delete leaves.

use saya_store::SpendingDay;
use serde_json::{Value, json};

use super::fixture::{MODEL, Rig};
use super::test_client::{Client, run};
use crate::commands::coding::parent_turn_provider::Reply;
use crate::spending::test_support::write;

/// Every answered request costs 10 US dollars or more at this price.
fn config(limits: &str) -> String {
    format!(
        "[memory]\nmode = 'off'\n[ai.prices.{MODEL}]\ninput_per_mtok = 1000000\n\
         output_per_mtok = 1000000\n[limits]\n{limits}\n"
    )
}

async fn open(client: &mut Client, rig: &Rig) -> String {
    let params = json!({"cwd": rig.folder, "mcpServers": []});
    let opened = client.call("session/new", params).await;
    let id = &opened["result"]["sessionId"];
    id.as_str().unwrap_or_else(|| panic!("{opened}")).to_owned()
}

async fn prompt(client: &mut Client, id: &str) -> Value {
    let params = json!({"sessionId": id, "prompt": [{"type": "text", "text": "go"}]});
    client.call("session/prompt", params).await
}

async fn get(client: &mut Client, id: &str) -> Value {
    let answer = client.call("_saya/spending/get", json!({"sessionId": id}));
    answer.await["result"].clone()
}

async fn change(client: &mut Client, spending: Value) -> Value {
    let planned = client
        .call("_saya/setup/plan", json!({ "spending": spending }))
        .await;
    let Some(plan) = planned["result"]["planId"].as_str() else {
        return planned;
    };
    let applied = client
        .call("_saya/setup/apply", json!({ "planId": plan }))
        .await;
    assert!(applied["result"].is_object(), "{applied}");
    planned
}

#[tokio::test]
async fn a_prompt_at_the_limit_pauses_and_a_raise_lets_the_chat_go_on() {
    let rig = Rig::new(
        "spending-stop",
        vec![Reply::Text("one"), Reply::Text("two")],
    );
    write(rig.config_home(), &config("session_cost_usd = 1"));
    let (_, ()) = run(rig.settings("coding"), async |client: &mut Client| {
        let wants = json!({"_meta": {"saya": {"spending": true}}});
        let first = client.initialize_with(wants).await;
        let capability = &first["result"]["agentCapabilities"]["_meta"]["saya"]["spending"];
        assert_eq!(capability["version"], 1, "{first}");
        let id = open(client, &rig).await;
        let answered = prompt(client, &id).await;
        assert!(answered["result"]["_meta"]["saya"].get("stopped").is_none());
        let seen = rig.provider.arrived();

        let paused = prompt(client, &id).await;
        assert_eq!(rig.provider.arrived(), seen, "nothing is sent");
        assert_eq!(paused["result"]["stopReason"], "end_turn", "{paused}");
        let why = &paused["result"]["_meta"]["saya"]["stopped"];
        assert_eq!(why["reason"], "cost", "{paused}");
        assert_eq!(why["spending"]["limit"], "chat", "{paused}");
        assert_eq!(why["spending"]["amount"], 1.0);
        assert!(why["spending"]["spent"].as_f64().unwrap() >= 1.0);
        let said: String = (client.notes.iter())
            .filter_map(|note| note["params"]["update"]["content"]["text"].as_str())
            .collect();
        assert!(said.contains("the spending limit for this chat"), "{said}");
        assert!(
            !said.contains("/usage") && !said.contains("limits"),
            "{said}"
        );

        let now = get(client, &id).await;
        assert_eq!(now["limits"]["chat"]["state"], "reached", "{now}");
        assert_eq!(now["chat"]["calls"], 1, "{now}");
        assert!(now["chat"]["estimated"].as_f64().unwrap() >= 1.0);
        assert_eq!(now["chat"]["reported"], 0.0);

        let planned = change(client, json!({"limits": {"chat": 100000}})).await;
        let row = &planned["result"]["changes"][0];
        assert_eq!(row["path"], "limits.session_cost_usd", "{planned}");
        let again = prompt(client, &id).await;
        assert!(
            again["result"]["_meta"]["saya"].get("stopped").is_none(),
            "{again}"
        );
        assert_eq!(rig.provider.arrived(), seen + 1);
    })
    .await;
}

/// The record keeps which limit it was, so a chat that is opened again says the
/// same as when it paused.
#[tokio::test]
async fn a_reopened_chat_says_which_limit_paused_it() {
    let rig = Rig::new("spending-replay", vec![Reply::Text("one")]);
    write(rig.config_home(), &config("session_cost_usd = 1"));
    let (_, (id, why)) = run(rig.settings("coding"), async |client: &mut Client| {
        client.initialize().await;
        let id = open(client, &rig).await;
        prompt(client, &id).await;
        let paused = prompt(client, &id).await;
        client.call("session/close", json!({"sessionId": id})).await;
        (id, paused["result"]["_meta"]["saya"]["stopped"].clone())
    })
    .await;
    assert_eq!(why["spending"]["limit"], "chat", "{why}");
    let (_, notes) = run(rig.settings("coding"), async |client: &mut Client| {
        client.initialize().await;
        let load = json!({"sessionId": id, "cwd": rig.folder, "mcpServers": []});
        client.call("session/load", load).await;
        client.notes.clone()
    })
    .await;
    let saya = (notes.iter())
        .map(|note| &note["params"]["update"]["_meta"]["saya"])
        .find(|saya| saya["ended"].is_object())
        .unwrap_or_else(|| panic!("no ending: {notes:?}"));
    assert_eq!(saya["stopped"], why, "{saya}");
    let reason = saya["ended"]["reason"].as_str().unwrap();
    assert!(
        reason.contains("the spending limit for this chat"),
        "{reason}"
    );
}

#[tokio::test]
async fn a_client_that_asks_is_told_at_eighty_percent_and_an_older_one_is_not() {
    for asks in [true, false] {
        let rig = Rig::new("spending-near", vec![Reply::Text("one")]);
        write(rig.config_home(), &config("session_cost_usd = 1000000"));
        let cost = {
            let (_, cost) = run(rig.settings("coding"), async |client: &mut Client| {
                client.initialize().await;
                let id = open(client, &rig).await;
                prompt(client, &id).await;
                get(client, &id).await["chat"]["amount"].as_f64().unwrap()
            })
            .await;
            cost
        };
        write(
            rig.config_home(),
            &config(&format!("session_cost_usd = {}", cost * 1.1)),
        );
        let (_, notes) = run(rig.settings("coding"), async |client: &mut Client| {
            client
                .initialize_with(json!({"_meta": {"saya": {"spending": asks}}}))
                .await;
            let id = open(client, &rig).await;
            prompt(client, &id).await;
            get(client, &id).await;
            client.notes.clone()
        })
        .await;
        let told: Vec<&Value> = (notes.iter())
            .filter(|note| note["method"] == "_saya/spending/notice")
            .collect();
        assert_eq!(told.len(), usize::from(asks), "{told:?}");
        if let Some(told) = told.first() {
            assert_eq!(told["params"]["kind"], "near");
            assert_eq!(told["params"]["limit"], "chat");
            assert!(told["params"]["sessionId"].is_string());
        }
    }
}

#[tokio::test]
async fn a_model_without_a_price_is_named_and_a_price_can_be_set_and_removed() {
    let rig = Rig::new("spending-price", vec![Reply::Text("one")]);
    rig.write_config("config.toml", "[memory]\nmode = 'off'\n");
    let (_, ()) = run(rig.settings("coding"), async |client: &mut Client| {
        client.initialize().await;
        let id = open(client, &rig).await;
        prompt(client, &id).await;
        let now = get(client, &id).await;
        assert_eq!(now["chat"]["unknownCalls"], 1, "{now}");
        assert_eq!(now["chat"]["amount"], 0.0);
        let named = now["unpricedModels"].as_array().unwrap();
        assert!(named.iter().any(|row| row["model"] == MODEL), "{now}");
        assert!(now["limits"]["day"]["amount"].is_null(), "{now}");

        change(
            client,
            json!({"prices": [{"model": MODEL, "input": 1, "output": 2.5}]}),
        )
        .await;
        let now = get(client, &id).await;
        let price = json!({"model": MODEL, "input": 1.0, "output": 2.5, "cachedInput": null});
        assert_eq!(now["prices"], json!([price]), "{now}");
        change(
            client,
            json!({"prices": [{"model": MODEL, "remove": true}]}),
        )
        .await;
        assert_eq!(get(client, &id).await["prices"], json!([]));
    })
    .await;
}

/// `config.toml` stays one an older version can read: the plan names the file
/// it changes, and writes no other.
#[tokio::test]
async fn a_day_limit_is_written_to_the_spending_file_alone() {
    let rig = Rig::new("spending-file", vec![]);
    let config = "[memory]\nmode = 'off'\n";
    rig.write_config("config.toml", config);
    let (_, ()) = run(rig.settings("coding"), async |client: &mut Client| {
        client.initialize().await;
        let planned = change(client, json!({"limits": {"day": 5}})).await;
        let file = rig.config_home().join("spending.toml");
        assert_eq!(planned["result"]["file"], json!(file), "{planned}");
        assert_eq!(planned["result"]["created"], true);
        let row = &planned["result"]["changes"][0];
        assert_eq!(row["path"], "limits.day_cost_usd", "{planned}");
        let both = change(client, json!({"limits": {"day": 6, "chat": 1}})).await;
        assert_eq!(both["result"]["changes"].as_array().unwrap().len(), 2);
        let written = std::fs::read_to_string(file).unwrap();
        assert_eq!(written, "[limits]\nday_cost_usd = 6.0\n");
        let kept = std::fs::read_to_string(rig.config_home().join("config.toml")).unwrap();
        assert_eq!(
            kept,
            format!("{config}\n[limits]\nsession_cost_usd = 1.0\n")
        );
    })
    .await;
}

/// Limits that cannot be read are not taken for none: nothing is sent, the
/// person is told why, and the chat goes on once the file is whole.
#[tokio::test]
async fn a_prompt_waits_while_the_limits_were_never_readable() {
    let rig = Rig::new("spending-unread", vec![Reply::Text("one")]);
    rig.write_config("config.toml", "[memory]\nmode = 'off'\n");
    rig.write_config("spending.toml", "[limits\n");
    let (_, ()) = run(rig.settings("coding"), async |client: &mut Client| {
        let wants = json!({"_meta": {"saya": {"spending": true}}});
        client.initialize_with(wants).await;
        let id = open(client, &rig).await;
        let paused = prompt(client, &id).await;
        assert_eq!(rig.provider.arrived(), 0, "nothing is sent");
        let why = &paused["result"]["_meta"]["saya"]["stopped"];
        assert_eq!(*why, json!({"reason": "cost"}), "{paused}");
        let notes = format!("{:?}", client.notes);
        assert!(
            notes.contains("spending.toml, could not be read"),
            "{notes}"
        );
        let now = get(client, &id).await;
        assert_eq!(now["problem"]["code"], "settings", "{now}");

        rig.write_config("spending.toml", "[limits]\nday_cost_usd = 5\n");
        let answered = prompt(client, &id).await;
        assert!(answered["result"]["_meta"]["saya"].get("stopped").is_none());
        let now = get(client, &id).await;
        assert!(now.get("problem").is_none(), "{now}");
        assert_eq!(now["limits"]["day"]["amount"], 5.0);

        rig.write_config("spending.toml", "[limits\n");
        let answered = prompt(client, &id).await;
        assert!(answered["result"]["_meta"]["saya"].get("stopped").is_none());
        for params in [json!({"sessionId": id}), json!({})] {
            let now = client.call("_saya/spending/get", params).await;
            let now = &now["result"];
            assert_eq!(now["limits"]["day"]["amount"], 5.0, "{now}");
            assert_eq!(now["problem"]["code"], "settings", "{now}");
        }
    })
    .await;
}

#[tokio::test]
async fn a_change_that_is_no_amount_is_refused_and_writes_nothing() {
    let rig = Rig::new("spending-bad", vec![]);
    rig.write_config("config.toml", "[memory]\nmode = 'off'\n");
    let (_, ()) = run(rig.settings("coding"), async |client: &mut Client| {
        client.initialize().await;
        for spending in [
            json!({}),
            json!({"limits": {}}),
            json!({"limits": {"day": 0}}),
            json!({"limits": {"day": -5}}),
            json!({"limits": {"day": "5"}}),
            json!({"limits": {"year": 5}}),
            json!({"prices": [{"model": "m", "input": 1}]}),
            json!({"prices": [{"model": "", "input": 1, "output": 1}]}),
            json!({"prices": [{"model": "m", "remove": false}]}),
            json!({"other": 1}),
        ] {
            let refused = change(client, spending.clone()).await;
            assert_eq!(refused["error"]["code"], -32602, "{spending}: {refused}");
        }
    })
    .await;
}

fn today() -> SpendingDay {
    use chrono::Datelike;
    let now = chrono::Local::now();
    SpendingDay::new(now.year(), now.month(), now.day())
}

fn record_holds(text: &str) -> bool {
    let path = crate::spending::record_path();
    ["", "-wal"].iter().any(|suffix| {
        let file = saya_store::state_sidecar_path(&path, suffix);
        let bytes = std::fs::read(file).unwrap_or_default();
        bytes.windows(text.len()).any(|at| at == text.as_bytes())
    })
}

#[tokio::test]
async fn a_deleted_chat_leaves_what_it_cost_and_not_its_id() {
    let rig = Rig::new("spending-delete", vec![Reply::Text("one")]);
    write(rig.config_home(), &config(""));
    let (_, (id, cost)) = run(rig.settings("coding"), async |client: &mut Client| {
        client.initialize().await;
        let id = open(client, &rig).await;
        prompt(client, &id).await;
        let cost = get(client, &id).await["chat"]["amount"].as_f64().unwrap();
        assert!(record_holds(&id));
        let deleted = client
            .call("session/delete", json!({"sessionId": id}))
            .await;
        assert_eq!(deleted["result"], json!({}), "{deleted}");
        assert!(!record_holds(&id));
        let now = get(client, &id).await;
        assert_eq!(now["chat"]["calls"], 0, "{now}");
        assert!(now["today"]["amount"].as_f64().unwrap() >= cost, "{now}");
        (id, cost)
    })
    .await;
    assert!(cost > 0.0);
    let store = saya_store::SpendingStore::open(&crate::spending::record_path())
        .await
        .unwrap();
    let left = store.totals(&today(), Some(&id)).await.unwrap();
    assert_eq!(left.chat.calls, 0);
}
