//! The recorded exchange a client can build against: a timer set, a refusal and
//! a list.

use super::*;
use crate::front::acp::test_client::Remind;
use crate::front::acp::transcript_tests::{
    Keep, check, normalised_keeping, without_database_capabilities,
};

#[tokio::test]
async fn reminder_transcript_is_stable() {
    let call = |arguments| Reply::Call {
        name: TOOL,
        arguments,
    };
    let rig = Rig::new(
        "d1-reminder",
        vec![
            call(json!({"action": "list"})),
            call(
                json!({"action": "set", "text": "Stand up", "at": "2026-12-25T09:30",
                        "repeat": "weekdays"}),
            ),
            call(json!({"action": "set", "in_seconds": 600})),
            call(json!({"action": "cancel", "id": "r1"})),
            Reply::Text("Done."),
        ],
    );
    let row = json!({"id": "r1", "text": "Stand up", "kind": "reminder",
                     "nextAt": "2026-12-25T09:30:00", "repeat": "weekdays"});
    let now = "2026-12-25T09:00";
    let (_, transcript) = run(rig.settings("coding"), async |client| {
        client.reminders.extend([
            Remind::Result(json!({"reminders": [], "now": now})),
            Remind::Result(json!({"reminder": row, "now": now})),
            Remind::Result(json!({"refused": "The list is full."})),
            Remind::Result(json!({"cancelled": true})),
        ]);
        let id = open(client, &rig, flag()).await;
        client.call("session/prompt", say(&id)).await;
        let keep = Keep {
            extensions: true,
            choices: true,
            ..Keep::default()
        };
        let recorded = normalised_keeping(client, &id, &rig.folder, keep);
        without_database_capabilities(recorded)
    })
    .await;
    check("d1_reminder", &transcript);
}
