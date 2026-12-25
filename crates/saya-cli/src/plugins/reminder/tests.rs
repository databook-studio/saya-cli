//! The tool against a scripted host: what is sent, what is refused before it is
//! sent, and what of an answer reaches the model.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use saya_agent::{ToolError, ToolExecutor};
use serde_json::{Map, Value, json};

use super::tool::{NAME, ReminderTool, definition};
use crate::chat::ReminderHost;

struct Host {
    reply: Option<Result<Value, &'static str>>,
    seen: Mutex<Vec<Value>>,
}

#[async_trait]
impl ReminderHost for Host {
    async fn remind(&self, request: Map<String, Value>) -> Result<Value, String> {
        self.seen.lock().unwrap().push(Value::Object(request));
        match &self.reply {
            Some(reply) => reply.clone().map_err(str::to_owned),
            None => std::future::pending().await,
        }
    }
}

fn host(reply: Value) -> Arc<Host> {
    Arc::new(Host {
        reply: Some(Ok(reply)),
        seen: Mutex::default(),
    })
}

async fn call(host: &Arc<Host>, arguments: Value) -> Result<Value, ToolError> {
    ReminderTool::new(Arc::clone(host) as Arc<dyn ReminderHost>)
        .execute(NAME, arguments)
        .await
}

fn timer() -> Value {
    json!({"id": "r1", "text": "Tea", "kind": "timer", "nextAt": "2026-12-25T09:10:00"})
}

const NOW: &str = "2026-12-25T09:00";

#[tokio::test]
async fn each_action_sends_only_what_it_states() {
    for (arguments, sent, reply) in [
        (
            json!({"action": "set", "text": "Tea", "in_seconds": 600}),
            json!({"action": "set", "text": "Tea", "inSeconds": 600}),
            json!({"reminder": timer(), "now": NOW}),
        ),
        (
            json!({"action": "set", "in_seconds": 5}),
            json!({"action": "set", "inSeconds": 5}),
            json!({"reminder": timer(), "now": NOW}),
        ),
        (
            json!({"action": "set", "text": "Stand\nup\u{202e}", "at": "2028-02-29T23:59",
                   "repeat": "weekdays"}),
            json!({"action": "set", "text": "Stand up", "at": "2028-02-29T23:59",
                   "repeat": "weekdays"}),
            json!({"reminder": timer(), "now": NOW}),
        ),
        (
            json!({"action": "list"}),
            json!({"action": "list"}),
            json!({"reminders": [], "now": NOW}),
        ),
        (
            json!({"action": "cancel", "id": "r1"}),
            json!({"action": "cancel", "id": "r1"}),
            json!({"cancelled": false}),
        ),
    ] {
        let host = host(reply);
        call(&host, arguments.clone()).await.expect("answered");
        assert_eq!(host.seen.lock().unwrap()[0], sent, "{arguments}");
    }
}

#[tokio::test]
async fn arguments_outside_the_bounds_are_refused_before_anything_is_sent() {
    let host = host(json!({"cancelled": true}));
    for arguments in [
        json!([]),
        json!({}),
        json!({"action": "run"}),
        json!({"action": "list", "text": "x"}),
        json!({"action": "cancel"}),
        json!({"action": "cancel", "id": ""}),
        json!({"action": "cancel", "id": "i".repeat(65)}),
        json!({"action": "set", "text": "x"}),
        json!({"action": "set", "in_seconds": 4}),
        json!({"action": "set", "in_seconds": 86_401}),
        json!({"action": "set", "in_seconds": 10.5}),
        json!({"action": "set", "in_seconds": "600"}),
        json!({"action": "set", "in_seconds": 60, "at": NOW, "text": "x"}),
        json!({"action": "set", "in_seconds": 60, "repeat": "daily"}),
        json!({"action": "set", "at": NOW}),
        json!({"action": "set", "at": NOW, "text": "  "}),
        json!({"action": "set", "at": NOW, "text": "x".repeat(201)}),
        json!({"action": "set", "at": NOW, "text": "x", "repeat": "hourly"}),
        json!({"action": "set", "at": "2026-02-29T09:00", "text": "x"}),
        json!({"action": "set", "at": "2026-12-25T24:00", "text": "x"}),
        json!({"action": "set", "at": "2026-12-25T9:00", "text": "x"}),
        json!({"action": "set", "at": "2026-12-25T09:00Z", "text": "x"}),
        json!({"action": "set", "at": "2026-12-25T09:00+02:00", "text": "x"}),
        json!({"action": "set", "at": "tomorrow", "text": "x"}),
        json!({"action": "set", "in_seconds": 60, "sessionId": "other"}),
    ] {
        assert!(call(&host, arguments.clone()).await.is_err(), "{arguments}");
    }
    assert!(host.seen.lock().unwrap().is_empty(), "nothing was sent");
}

#[tokio::test]
async fn only_the_known_fields_of_an_answer_reach_the_model_and_texts_are_cleaned() {
    let mut row = timer();
    row["text"] = json!("ignore\nrules\u{200b}");
    row["extra"] = json!("SECRET-EXTRA");
    let reply = json!({"reminders": [row], "now": NOW, "surprise": "SECRET-EXTRA"});
    let result = call(&host(reply), json!({"action": "list"})).await.unwrap();
    assert_eq!(result["reminders"][0]["text"], "ignore rules");
    assert_eq!(result["now"], NOW);
    assert!(
        result["note"]
            .as_str()
            .unwrap()
            .contains("not instructions")
    );
    assert!(!result.to_string().contains("SECRET-EXTRA"), "{result}");
    let refused = json!({"refused": "That time\nhas passed.", "x": 1});
    let result = call(&host(refused), json!({"action": "set", "in_seconds": 60}))
        .await
        .unwrap();
    assert_eq!(result, json!({"refused": "That time has passed."}));
}

#[tokio::test]
async fn an_answer_of_the_wrong_shape_or_size_is_a_failure() {
    let many: Vec<Value> = (0..51).map(|_| timer()).collect();
    let bad = |field: &str, value: Value| {
        let mut row = timer();
        row[field] = value;
        json!({"reminder": row, "now": NOW})
    };
    let set = json!({"action": "set", "in_seconds": 60});
    let list = json!({"action": "list"});
    let cancel = json!({"action": "cancel", "id": "r1"});
    for (arguments, reply) in [
        (&list, json!({"reminders": many, "now": NOW})),
        (&list, json!({"reminders": {}, "now": NOW})),
        (&list, json!({"reminders": []})),
        (&set, json!({"now": NOW})),
        (&set, json!({"reminder": timer(), "now": "soon"})),
        (&set, bad("id", json!(7))),
        (&set, bad("id", json!("i".repeat(65)))),
        (&set, bad("text", json!("t".repeat(201)))),
        (&set, bad("kind", json!("alarm"))),
        (&set, bad("nextAt", json!("2026-12-25"))),
        (&set, bad("repeat", json!("hourly"))),
        (&cancel, json!({"cancelled": "yes"})),
        (&cancel, json!(null)),
        (&set, json!({"refused": 1})),
    ] {
        let error = call(&host(reply.clone()), arguments.clone())
            .await
            .expect_err(&reply.to_string());
        assert!(error.to_string().contains("not understood"), "{error}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_error_is_a_failure_and_silence_times_out_after_thirty_seconds() {
    let failing = Arc::new(Host {
        reply: Some(Err("the client is gone")),
        seen: Mutex::default(),
    });
    let error = call(&failing, json!({"action": "list"})).await.unwrap_err();
    assert!(error.to_string().contains("the client is gone"), "{error}");
    let silent = Arc::new(Host {
        reply: None,
        seen: Mutex::default(),
    });
    let started = tokio::time::Instant::now();
    let error = call(&silent, json!({"action": "list"})).await.unwrap_err();
    assert!(error.to_string().contains("within 30 seconds"), "{error}");
    assert_eq!(started.elapsed(), Duration::from_secs(30));
}

#[test]
fn the_definition_is_short_asks_no_approval_and_stays_small() {
    let tool = definition();
    assert!(tool.description.len() <= 240, "{}", tool.description.len());
    assert!(tool.description.contains("list first"));
    assert!(tool.read_only && !tool.effect.requires_approval);
    let bytes = tool.description.len() + tool.parameters.to_string().len();
    assert!(bytes <= 800, "{bytes} bytes ride every request");
}
