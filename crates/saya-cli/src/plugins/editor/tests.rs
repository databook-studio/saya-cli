//! The tool against a scripted host: arguments, answers, bounds and time.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use saya_agent::{ToolError, ToolExecutor};
use serde_json::{Value, json};

use super::tool::{InsertTool, NAME, definition};
use crate::chat::EditorHost;
use crate::chat::editor::{Insertion, Target};

enum Answer {
    Applied(bool),
    Fault(&'static str),
    Never,
}

struct Host {
    answer: Answer,
    seen: Mutex<Vec<Insertion>>,
}

impl Host {
    fn new(answer: Answer) -> Arc<Self> {
        Arc::new(Self {
            answer,
            seen: Mutex::default(),
        })
    }
}

#[async_trait]
impl EditorHost for Host {
    async fn insert(&self, insertion: Insertion) -> Result<bool, String> {
        self.seen.lock().unwrap().push(insertion);
        match self.answer {
            Answer::Applied(applied) => Ok(applied),
            Answer::Fault(reason) => Err(reason.to_owned()),
            Answer::Never => std::future::pending().await,
        }
    }
}

async fn call(host: &Arc<Host>, arguments: Value) -> Result<Value, ToolError> {
    InsertTool::new(Arc::clone(host) as Arc<dyn EditorHost>)
        .execute(NAME, arguments)
        .await
}

fn message(error: &ToolError) -> String {
    error.to_string()
}

#[tokio::test]
async fn an_applied_insertion_is_reported_and_carries_the_arguments() {
    let host = Host::new(Answer::Applied(true));
    let result = call(
        &host,
        json!({"text": "select 1", "language": "sql", "target": "newCell"}),
    )
    .await
    .unwrap();
    assert_eq!(result["applied"], true);
    assert_eq!(
        host.seen.lock().unwrap()[0],
        Insertion {
            text: "select 1".into(),
            language: Some("sql".into()),
            target: Target::NewCell,
        }
    );
}

#[tokio::test]
async fn a_declined_insertion_says_nothing_changed() {
    let host = Host::new(Answer::Applied(false));
    let result = call(&host, json!({"text": "select 1"})).await.unwrap();
    assert_eq!(result["applied"], false);
    assert!(result["note"].as_str().unwrap().contains("declined"));
    assert_eq!(host.seen.lock().unwrap()[0].target, Target::Cursor);
}

#[tokio::test]
async fn a_host_fault_is_an_error_with_its_reason() {
    let host = Host::new(Answer::Fault("no active editor"));
    let error = call(&host, json!({"text": "x"})).await.unwrap_err();
    assert!(message(&error).contains("no active editor"), "{error}");
}

#[tokio::test(start_paused = true)]
async fn a_host_that_never_answers_times_out() {
    let host = Host::new(Answer::Never);
    let tool = InsertTool::waiting(
        Arc::clone(&host) as Arc<dyn EditorHost>,
        Duration::from_secs(5),
    );
    let error = tool.execute(NAME, json!({"text": "x"})).await.unwrap_err();
    assert!(
        message(&error).contains("did not answer within 5 seconds"),
        "{error}"
    );
}

#[tokio::test]
async fn bad_arguments_never_reach_the_host() {
    let host = Host::new(Answer::Applied(true));
    for arguments in [
        json!({}),
        json!({"text": 1}),
        json!({"text": "x", "target": "left"}),
        json!({"text": "x", "language": ""}),
        json!({"text": "x", "language": "a b"}),
        json!({"text": "x".repeat(super::MAX_TEXT_BYTES + 1)}),
        json!({"text": "x", "other": true}),
        json!("text"),
    ] {
        assert!(call(&host, arguments.clone()).await.is_err(), "{arguments}");
    }
    assert!(host.seen.lock().unwrap().is_empty());
}

#[test]
fn the_definition_is_short_and_runs_nothing() {
    let definition = definition();
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    assert!(definition.description.len() <= crate::perf_guard::TOOL_DESCRIPTION_CAP);
    assert!(definition.description.len() <= 240);
    assert!(definition.read_only);
    assert!(!definition.effect.requires_approval && !definition.effect.external_side_effect);
}
