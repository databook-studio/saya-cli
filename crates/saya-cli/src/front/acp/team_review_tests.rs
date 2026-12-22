//! A writing worker's changes over the protocol: reviewed as a diff, applied
//! only after the person says yes, and refused where there is nothing to apply.

use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

use super::super::super::test_client::{Client, Perm, run};
use super::{announced, launch, open, say, team, until_status};
use crate::commands::coding::parent_turn_provider::Reply;

pub(super) fn git(folder: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "core.hooksPath=/dev/null",
            "-C",
        ])
        .arg(folder)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The rig's folder as a Git repository holding `tracked.txt`.
pub(super) fn repository(folder: &Path) {
    git(folder, &["init", "-q"]);
    std::fs::write(folder.join("tracked.txt"), "original\n").unwrap();
    git(folder, &["add", "-A"]);
    git(folder, &["commit", "-q", "-m", "first"]);
}

pub(super) fn writer_script() -> Vec<Reply> {
    vec![
        Reply::Write {
            path: "made.txt",
            content: "from the worker\n",
        },
        Reply::Text("wrote made.txt\nOpen issues: none"),
    ]
}

pub(super) fn writer_lead() -> Vec<Reply> {
    vec![
        launch(json!({"subagent_type": "general"})),
        Reply::Text("lead moved on"),
    ]
}

fn child(client: &Client) -> String {
    announced(client)[0]["childSessionId"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The permission requests that are about applying changes.
fn applies(client: &Client) -> Vec<&Value> {
    client
        .asked
        .iter()
        .filter(|ask| {
            ask["params"]["toolCall"]["title"]
                .as_str()
                .is_some_and(|t| t.starts_with("Apply"))
        })
        .collect()
}

#[tokio::test]
async fn a_writers_changes_are_reviewed_then_applied_after_the_person_says_yes() {
    let t = team("team-apply", writer_lead(), writer_script());
    repository(&t.lead.folder);
    let (_, (review, applied, asked, worker_ask)) =
        run(t.lead.settings("coding"), async |client| {
            client
                .policy
                .extend([Perm::Select("allow_once"), Perm::Select("allow_once")]);
            let id = open(client, &t.lead).await;
            client.call("session/prompt", say(&id)).await;
            until_status(client, "done").await;
            let params = json!({"sessionId": id, "workerId": child(client)});
            let review = client.call("_saya/team/review", params.clone()).await;
            let applied = client.call("_saya/team/apply", params).await;
            let asked = applies(client).into_iter().cloned().collect::<Vec<_>>();
            let worker_ask = client
                .asked
                .iter()
                .find(|ask| ask.pointer("/params/_meta/saya/worker").is_some())
                .cloned();
            (review, applied, asked, worker_ask)
        })
        .await;
    assert_eq!(
        review["result"]["files"],
        json!([{"path": "made.txt", "added": 1, "removed": 0}]),
        "{review}"
    );
    assert!(
        review["result"]["diff"]
            .as_str()
            .unwrap()
            .contains("+from the worker")
    );
    assert_eq!(review["result"]["truncated"], false);
    assert_eq!(
        applied["result"],
        json!({"applied": true, "files": ["made.txt"]}),
        "{applied}"
    );
    assert_eq!(
        std::fs::read_to_string(t.lead.folder.join("made.txt")).unwrap(),
        "from the worker\n"
    );
    assert_eq!(asked.len(), 1, "one permission, for the apply: {asked:?}");
    assert_eq!(
        asked[0]["params"]["_meta"]["saya"]["worker"]["label"],
        "look around"
    );
    assert!(
        worker_ask.is_some(),
        "a worker's own request names the worker"
    );
}

#[tokio::test]
async fn declining_the_apply_changes_nothing() {
    let t = team("team-decline", writer_lead(), writer_script());
    repository(&t.lead.folder);
    let (_, (refused, asked)) = run(t.lead.settings("coding"), async |client| {
        client
            .policy
            .extend([Perm::Select("allow_once"), Perm::Select("reject_once")]);
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        until_status(client, "done").await;
        let params = json!({"sessionId": id, "workerId": child(client)});
        let refused = client.call("_saya/team/apply", params).await;
        (refused, applies(client).len())
    })
    .await;
    assert_eq!(refused["error"]["code"], -32002, "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("declined"),
        "{refused}"
    );
    assert_eq!(asked, 1);
    assert!(!t.lead.folder.join("made.txt").exists());
}

#[tokio::test]
async fn a_worker_with_no_changes_or_still_running_is_refused() {
    let t = team(
        "team-none",
        vec![launch(json!({})), Reply::Text("lead moved on")],
        vec![Reply::Text("nothing to change")],
    );
    t.worker.hold_request(0);
    let (_, (running, done_review, done_apply, asked)) =
        run(t.lead.settings("coding"), async |client| {
            let id = open(client, &t.lead).await;
            client.call("session/prompt", say(&id)).await;
            let params = json!({"sessionId": id, "workerId": child(client)});
            let running = client.call("_saya/team/apply", params.clone()).await;
            t.worker.release();
            until_status(client, "done").await;
            let done_review = client.call("_saya/team/review", params.clone()).await;
            let done_apply = client.call("_saya/team/apply", params).await;
            (running, done_review, done_apply, applies(client).len())
        })
        .await;
    assert_eq!(running["error"]["code"], -32002);
    assert!(
        running["error"]["message"]
            .as_str()
            .unwrap()
            .contains("still running"),
        "{running}"
    );
    assert_eq!(done_review["error"]["code"], -32002);
    assert!(
        done_review["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no changes"),
        "{done_review}"
    );
    assert_eq!(done_apply["error"]["code"], -32002);
    assert_eq!(asked, 0, "nothing was put to the person");
}

#[tokio::test]
async fn a_worker_waiting_on_the_person_says_so_in_the_list() {
    let t = team("team-waiting", writer_lead(), writer_script());
    repository(&t.lead.folder);
    let (_, (waiting, asked)) = run(t.lead.settings("coding"), async |client| {
        client.policy.push_back(Perm::Hold);
        let id = open(client, &t.lead).await;
        client.call("session/prompt", say(&id)).await;
        while client.asked.is_empty() {
            client.pump().await;
        }
        let waiting = client
            .call("_saya/team/list", json!({"sessionId": id}))
            .await;
        (waiting, client.asked[0].clone())
    })
    .await;
    assert_eq!(
        waiting["result"]["workers"][0]["status"], "waiting_approval",
        "{waiting}"
    );
    assert_eq!(
        asked["params"]["_meta"]["saya"]["worker"]["id"], waiting["result"]["workers"][0]["id"],
        "the request and the row name the same worker"
    );
}
