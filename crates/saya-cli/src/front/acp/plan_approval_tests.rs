//! The `plan` mode and its handoff: a turn that ends in plan mode puts the
//! finished plan to the host as `session/request_permission`; approving it
//! leaves plan mode, keeping it keeps planning.

use serde_json::{Value, json};

use super::fixture::Rig;
use super::test_client::{Client, Perm, run};
use crate::commands::coding::parent_turn_provider::Reply;

async fn open(client: &mut Client, rig: &Rig) -> String {
    client.initialize().await;
    let opened = client
        .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
        .await;
    opened["result"]["sessionId"].as_str().unwrap().to_owned()
}

fn say(session: &str, text: &str) -> Value {
    json!({"sessionId": session, "prompt": [{"type": "text", "text": text}]})
}

async fn set_mode(client: &mut Client, session: &str, mode: &str) -> Value {
    client
        .call(
            "session/set_mode",
            json!({"sessionId": session, "modeId": mode}),
        )
        .await
}

fn mode_updates(client: &Client) -> Vec<String> {
    client
        .notes
        .iter()
        .map(|n| &n["params"]["update"])
        .filter(|u| u["sessionUpdate"] == "current_mode_update")
        .map(|u| u["currentModeId"].as_str().unwrap().to_owned())
        .collect()
}

async fn current_mode(client: &mut Client, session: &str) -> String {
    let answer = client
        .call(
            "session/set_config_option",
            json!({"sessionId": session, "configId": "mode", "value": "plan"}),
        )
        .await;
    let options = answer["result"]["configOptions"]
        .as_array()
        .unwrap()
        .clone();
    options.iter().find(|o| o["id"] == "mode").unwrap()["currentValue"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn plan_is_an_offered_mode_after_the_others() {
    let rig = Rig::new("plan-offer", vec![]);
    let (_, (opened, set, config)) = run(rig.settings("coding"), async |client| {
        client.initialize().await;
        let opened = client
            .call("session/new", json!({"cwd": rig.folder, "mcpServers": []}))
            .await;
        let id = opened["result"]["sessionId"].as_str().unwrap().to_owned();
        let set = set_mode(client, &id, "plan").await;
        let config = current_mode(client, &id).await;
        (opened, set, config)
    })
    .await;
    let ids: Vec<&str> = opened["result"]["modes"]["availableModes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["ask", "accept-edits", "read-only", "plan"]);
    assert!(set["result"].is_object(), "{set}");
    assert_eq!(config, "plan");
}

#[tokio::test]
async fn approving_the_plan_leaves_plan_mode_for_the_mode_before_it() {
    let rig = Rig::new(
        "plan-approve",
        vec![
            Reply::Text("1. add the table\n2. migrate"),
            Reply::Text("carried out"),
        ],
    );
    let (_, (asked, updates, mode)) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("approve_plan"));
        let id = open(client, &rig).await;
        set_mode(client, &id, "accept-edits").await;
        set_mode(client, &id, "plan").await;
        let answer = client
            .call("session/prompt", say(&id, "plan the change"))
            .await;
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        client.notes_until(client.notes.len()).await;
        let mode = mode_from_last_update(client);
        (client.asked.clone(), mode_updates(client), mode)
    })
    .await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    let params = &asked[0]["params"];
    assert_eq!(params["toolCall"]["title"], "Approve plan");
    assert_eq!(params["toolCall"]["kind"], "switch_mode");
    assert!(
        params["toolCall"]["content"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("add the table")
    );
    let options: Vec<(&str, &str)> = params["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| (o["optionId"].as_str().unwrap(), o["name"].as_str().unwrap()))
        .collect();
    assert_eq!(
        options,
        [
            ("approve_plan", "Approve plan"),
            ("keep_planning", "Keep planning")
        ]
    );
    assert_eq!(
        updates.last().map(String::as_str),
        Some("accept-edits"),
        "{updates:?}"
    );
    assert_eq!(mode, "accept-edits");
}

fn mode_from_last_update(client: &Client) -> String {
    mode_updates(client).last().cloned().unwrap_or_default()
}

#[tokio::test]
async fn keeping_the_plan_stays_in_plan_mode_and_so_does_any_other_answer() {
    for (label, reply) in [
        ("keep", Perm::Select("keep_planning")),
        ("cancel", Perm::Cancelled),
        ("error", Perm::Error(-32000)),
        ("other", Perm::Select("allow_once")),
    ] {
        let rig = Rig::new(&format!("plan-{label}"), vec![Reply::Text("the plan")]);
        let (_, (asked, updates)) = run(rig.settings("coding"), async |client| {
            client.policy.push_back(reply.clone());
            let id = open(client, &rig).await;
            set_mode(client, &id, "plan").await;
            client.call("session/prompt", say(&id, "plan it")).await;
            client.notes_until(client.notes.len()).await;
            (client.asked.len(), mode_updates(client))
        })
        .await;
        assert_eq!(asked, 1, "{label}");
        assert_eq!(updates, ["plan"], "{label}: only the switch into plan");
    }
}

#[tokio::test]
async fn no_plan_is_offered_outside_plan_mode() {
    let rig = Rig::new("plan-none", vec![Reply::Text("an answer")]);
    let (_, asked) = run(rig.settings("coding"), async |client| {
        let id = open(client, &rig).await;
        client.call("session/prompt", say(&id, "hello")).await;
        client.asked.len()
    })
    .await;
    assert_eq!(asked, 0);
}

#[tokio::test]
async fn plan_mode_is_read_only_so_a_write_is_refused() {
    let rig = Rig::new(
        "plan-readonly",
        vec![
            Reply::Write {
                path: "out.txt",
                content: "x",
            },
            Reply::Text("could not write"),
        ],
    );
    let (_, _) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Select("keep_planning"));
        let id = open(client, &rig).await;
        set_mode(client, &id, "plan").await;
        client.call("session/prompt", say(&id, "write it")).await;
    })
    .await;
    assert!(!rig.folder.join("out.txt").exists());
}

#[tokio::test]
async fn a_cancel_while_the_plan_waits_keeps_planning() {
    let rig = Rig::new("plan-cancel", vec![Reply::Text("the plan")]);
    let (_, (answer, updates)) = run(rig.settings("coding"), async |client| {
        client.policy.push_back(Perm::Hold);
        let id = open(client, &rig).await;
        set_mode(client, &id, "plan").await;
        client
            .send(json!({"jsonrpc":"2.0","id":95,"method":"session/prompt","params":say(&id, "plan")}))
            .await;
        while client.asked.is_empty() {
            let frame = client.frame().await.expect("the server is there");
            if frame.get("method").is_some() && frame.get("id").is_some() {
                client.answer_server_request(&frame).await;
            } else {
                client.notes.push(frame);
            }
        }
        client.notify("session/cancel", json!({"sessionId": id})).await;
        let answer = client.answer().await;
        (answer, mode_updates(client))
    })
    .await;
    assert_eq!(answer["id"], 95);
    assert_eq!(updates, ["plan"]);
}
