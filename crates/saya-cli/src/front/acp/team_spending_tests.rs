//! A worker that a spending limit stopped says which one, wherever its end is
//! reported, and what the person can do after a raise.

use serde_json::{Value, json};

use super::super::super::test_client::{Client, Perm, run};
use super::team_review_tests::{repository, writer_lead, writer_script};
use super::{Team, announced, launch, open, say, team, until_status};
use crate::commands::coding::parent_turn_provider::Reply;

/// The worker's first request uses the chat's limit up; the lead's model has no
/// price, so its calls do not count.
fn limited(t: &Team) {
    t.lead
        .append_config("config.toml", "[limits]\nsession_cost_usd = 1\n");
    t.lead.append_config(
        "spending.toml",
        "[ai.prices.worker-model]\ninput_per_mtok = 1000000\noutput_per_mtok = 1000000\n",
    );
}

fn read() -> Reply {
    Reply::Call {
        name: "read",
        arguments: json!({"path": "tracked.txt"}),
    }
}

fn names_the_limit(stopped: &Value) {
    assert_eq!(stopped["reason"], "cost", "{stopped}");
    assert_eq!(stopped["spending"]["limit"], "chat", "{stopped}");
    assert_eq!(stopped["spending"]["amount"], 1.0, "{stopped}");
    assert!(stopped["spending"]["spent"].as_f64().unwrap() >= 1.0);
}

/// What `session/list` and `session/load` say of a helper's session.
async fn kept(client: &mut Client, t: &Team, child: &Value) -> [Value; 2] {
    let folder = json!({"cwd": t.lead.folder});
    let list = client.call("session/list", folder).await;
    let rows = list["result"]["sessions"].as_array().unwrap().clone();
    let row = rows.iter().find(|row| row["sessionId"] == *child).unwrap();
    let load = json!({"sessionId": child, "cwd": t.lead.folder, "mcpServers": []});
    let loaded = client.call("session/load", load).await;
    [
        row["_meta"]["saya"].clone(),
        loaded["result"]["_meta"]["saya"].clone(),
    ]
}

async fn listed(client: &mut Client, id: &str) -> Value {
    let list = client.call("_saya/team/list", json!({"sessionId": id}));
    list.await["result"]["workers"][0].clone()
}

#[tokio::test]
async fn a_writer_stopped_by_a_limit_says_so_and_its_changes_can_be_applied() {
    let t = team("spend-writer", writer_lead(), writer_script());
    limited(&t);
    repository(&t.lead.folder);
    let (_, ()) = run(t.lead.settings("coding"), async |client| {
        let yes = || Perm::Select("allow_once");
        client.policy.extend([yes(), yes()]);
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        until_status(client, "failed").await;
        assert_eq!(t.worker.arrived(), 1);
        let end = announced(client).last().unwrap().clone();
        names_the_limit(&end["stopped"]);
        let worker = listed(client, &id).await;
        assert_eq!(worker["status"], "failed", "{worker}");
        names_the_limit(&worker["stopped"]);
        let live = client.notes.iter().any(|note| {
            let worker = &note["params"]["update"]["_meta"]["saya"]["team"]["worker"];
            worker["stopped"]["spending"]["limit"] == "chat"
        });
        assert!(live, "the live update says it too");
        // What it made is there, without a raise.
        let params = json!({"sessionId": id, "workerId": end["childSessionId"]});
        let applied = client.call("_saya/team/apply", params).await;
        assert_eq!(applied["result"]["applied"], true, "{applied}");
        assert!(t.lead.folder.join("made.txt").exists());
    })
    .await;
}

#[tokio::test]
async fn after_a_raise_the_lead_reads_why_its_worker_stopped_and_can_start_another() {
    let t = team(
        "spend-again",
        vec![
            launch(json!({})),
            Reply::Text("lead moved on"),
            launch(json!({})),
            Reply::Text("lead started another"),
        ],
        vec![read(), Reply::Text("the second worker found it")],
    );
    limited(&t);
    let (_, ()) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        until_status(client, "failed").await;
        names_the_limit(&announced(client).last().unwrap()["stopped"]);

        let raise = json!({"spending": {"limits": {"chat": 100000}}});
        let planned = client.call("_saya/setup/plan", raise).await;
        let plan = json!({"planId": planned["result"]["planId"]});
        client.call("_saya/setup/apply", plan).await;
        let next = client.call("session/prompt", say(&id)).await;
        assert!(next["result"]["_meta"]["saya"].get("stopped").is_none());
        until_status(client, "done").await;
        let done = announced(client).last().unwrap().clone();
        assert!(done.get("stopped").is_none(), "{done}");
    })
    .await;
    let bodies = t.lead.provider.bodies();
    let told = bodies
        .iter()
        .any(|body| body.contains("failure_class") && body.contains("cost"));
    assert!(told, "the lead's next request carries the worker's end");
}

/// A helper of the turn itself: the same words, in the same place.
#[tokio::test]
async fn a_helper_in_the_foreground_says_the_same() {
    let t = team(
        "spend-foreground",
        vec![launch(json!({"background": false})), Reply::Text("unasked")],
        vec![read(), Reply::Text("unasked")],
    );
    limited(&t);
    let (_, (paused, end, calls, kept)) = run(t.lead.settings("coding"), async |client| {
        let id = open(client, &t.lead).await;
        let paused = client.call("session/prompt", say(&id)).await;
        let calls: Vec<Value> = (client.notes.iter())
            .map(|note| note["params"]["update"].clone())
            .filter(|update| update["sessionUpdate"] == "tool_call_update")
            .collect();
        let end = announced(client).last().unwrap().clone();
        let kept = kept(client, &t, &end["childSessionId"]).await;
        (paused, end, calls, kept)
    })
    .await;
    // The call that ran it did not complete, and what is saved says the same.
    assert_eq!(calls.last().unwrap()["status"], "failed", "{calls:?}");
    for saya in kept {
        assert_eq!(saya["status"], "failed", "{saya}");
        names_the_limit(&saya["stopped"]);
    }
    assert_eq!(end["status"], "failed", "{end}");
    names_the_limit(&end["stopped"]);
    names_the_limit(&paused["result"]["_meta"]["saya"]["stopped"]);
}
