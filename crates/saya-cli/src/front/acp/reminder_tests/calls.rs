//! A model call as the client sees it: one request, its answer, and every way
//! it does not come.

use super::*;
use crate::front::acp::test_client::Remind;

async fn called(reply: Remind, mode: Option<&str>) -> (Vec<Value>, Vec<String>, Vec<Value>) {
    let arguments = json!({"action": "set", "text": "Tea", "in_seconds": 600});
    let rig = Rig::new(
        &fresh("rem-call"),
        vec![
            Reply::Call {
                name: TOOL,
                arguments,
            },
            Reply::Text("done"),
        ],
    );
    let (_, out) = run(rig.settings("coding"), async |client| {
        client.reminders.push_back(reply);
        let id = open(client, &rig, flag()).await;
        if let Some(mode) = mode {
            let params = json!({"sessionId": id, "modeId": mode});
            client.call("session/set_mode", params).await;
        }
        let answer = client.call("session/prompt", say(&id)).await;
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
        for request in &mut client.asked_reminders {
            assert_eq!(request["params"]["sessionId"], id);
        }
        // Plan mode ends its turn by offering the plan; no call is approved.
        let approvals = client
            .asked
            .iter()
            .filter(|ask| ask["params"]["toolCall"]["title"] != "Approve plan");
        assert_eq!(approvals.count(), 0, "{:?}", client.asked);
        (
            client.asked_reminders.clone(),
            rig.provider.bodies(),
            client.notes.clone(),
        )
    })
    .await;
    out
}

#[tokio::test]
async fn a_call_becomes_one_request_with_no_approval_in_any_mode() {
    let answer = json!({"reminder": {"id": "r1", "text": "Tea", "kind": "timer",
                        "nextAt": "2026-12-25T09:10:00"}, "now": "2026-12-25T09:00"});
    for mode in [None, Some("read-only"), Some("plan")] {
        let (asked, bodies, _) = called(Remind::Result(answer.clone()), mode).await;
        assert_eq!(asked.len(), 1, "{mode:?}");
        let params = &asked[0]["params"];
        assert_eq!(params["action"], "set");
        assert_eq!(params["inSeconds"], 600);
        assert_eq!(params["text"], "Tea");
        assert!(bodies[1].contains("2026-12-25T09:10:00"), "{}", bodies[1]);
    }
}

#[tokio::test]
async fn an_error_or_a_malformed_answer_is_a_failed_call() {
    for (reply, expected) in [
        (Remind::Error, "no reminders here"),
        (Remind::Result(json!({"ok": 1})), "not understood"),
    ] {
        let (_, bodies, _) = called(reply, None).await;
        assert!(bodies[1].contains(expected), "{}", bodies[1]);
    }
}

#[tokio::test]
async fn a_cancelled_turn_and_a_gone_client_end_the_wait() {
    let rig = Rig::new(
        &fresh("rem-cancel"),
        vec![Reply::Call {
            name: TOOL,
            arguments: json!({"action": "list"}),
        }],
    );
    let started = std::time::Instant::now();
    run(rig.settings("coding"), async |client| {
        client.reminders.push_back(Remind::Hold);
        let id = open(client, &rig, flag()).await;
        let turn = client.begin("session/prompt", say(&id)).await;
        while client.asked_reminders.is_empty() {
            client.pump().await;
        }
        client
            .notify("session/cancel", json!({"sessionId": id}))
            .await;
        let answer = client.finish(turn).await;
        assert_eq!(answer["result"]["stopReason"], "cancelled", "{answer}");
    })
    .await;
    // And a client that leaves without answering.
    let rig = Rig::new(
        &fresh("rem-gone"),
        vec![Reply::Call {
            name: TOOL,
            arguments: json!({"action": "list"}),
        }],
    );
    run(rig.settings("coding"), async |client| {
        client.reminders.push_back(Remind::Hold);
        let id = open(client, &rig, flag()).await;
        client.begin("session/prompt", say(&id)).await;
        while client.asked_reminders.is_empty() {
            client.pump().await;
        }
    })
    .await;
    assert!(started.elapsed() < std::time::Duration::from_secs(25));
}
