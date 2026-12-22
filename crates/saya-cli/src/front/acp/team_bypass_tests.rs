//! A worker in a Bypass chat follows the chat's posture, as the terminal's
//! helpers do: its own edits are not put to the editor. The same worker in an
//! `ask` chat is asked (the control), and what it wrote still has to be
//! applied by the person.

use serde_json::json;

use super::super::super::test_client::{Perm, run};
use super::team_review_tests::{repository, writer_lead, writer_script};
use super::{announced, open, say, team, until_status};

fn worker_asks(client: &super::super::super::test_client::Client) -> usize {
    client
        .asked
        .iter()
        .filter(|ask| ask.pointer("/params/_meta/saya/worker").is_some())
        .count()
}

async fn worker_asks_in(label: &str, bypass: bool) -> (usize, serde_json::Value) {
    let t = team(label, writer_lead(), writer_script());
    if bypass {
        t.lead.append_config(
            "config.toml",
            "[permissions]\nallow_bypass_in_editors = true\n",
        );
    }
    repository(&t.lead.folder);
    let (_, out) = run(t.lead.settings("coding"), async |client| {
        client
            .policy
            .extend([Perm::Select("allow_once"), Perm::Select("allow_once")]);
        let id = open(client, &t.lead).await;
        if bypass {
            let set = client
                .call(
                    "session/set_mode",
                    json!({"sessionId": id, "modeId": "bypass"}),
                )
                .await;
            assert!(set["result"].is_object(), "{set}");
        }
        client.call("session/prompt", say(&id)).await;
        until_status(client, "done").await;
        let child = announced(client)[0]["childSessionId"]
            .as_str()
            .unwrap()
            .to_owned();
        let params = json!({"sessionId": id, "workerId": child});
        let review = client.call("_saya/team/review", params).await;
        (worker_asks(client), review)
    })
    .await;
    out
}

#[tokio::test]
async fn a_worker_follows_the_chats_bypass_and_an_ask_chat_still_asks() {
    let (asked_in_ask, review_ask) = worker_asks_in("team-byp-ask", false).await;
    assert_eq!(
        asked_in_ask, 1,
        "control: the worker's write is put to the editor"
    );
    let (asked_in_bypass, review) = worker_asks_in("team-byp-on", true).await;
    assert_eq!(
        asked_in_bypass, 0,
        "bypass asks nothing for the worker's write"
    );
    assert_eq!(
        review["result"]["files"], review_ask["result"]["files"],
        "{review}"
    );
    assert_eq!(review["result"]["files"][0]["path"], "made.txt");
}
