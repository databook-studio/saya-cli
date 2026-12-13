//! The tool against a scripted host: arguments, answers, bounds and time.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use saya_agent::{ToolError, ToolExecutor};
use serde_json::{Value, json};

use super::tool::{AskTool, NAME, definition};
use crate::chat::AskHost;
use crate::chat::ask::{Answered, UserQuestion};

enum Reply {
    Words(&'static str),
    Cancelled,
    Fault(&'static str),
    Never,
}

struct Host {
    reply: Reply,
    seen: Mutex<Vec<UserQuestion>>,
}

#[async_trait]
impl AskHost for Host {
    async fn ask(&self, question: UserQuestion) -> Result<Answered, String> {
        self.seen.lock().unwrap().push(question);
        match self.reply {
            Reply::Words(words) => Ok(Answered::Text(words.to_owned())),
            Reply::Cancelled => Ok(Answered::Cancelled),
            Reply::Fault(reason) => Err(reason.to_owned()),
            Reply::Never => std::future::pending().await,
        }
    }
}

fn host(reply: Reply) -> Arc<Host> {
    Arc::new(Host {
        reply,
        seen: Mutex::default(),
    })
}

async fn call(host: &Arc<Host>, arguments: Value) -> Result<Value, ToolError> {
    AskTool::new(Arc::clone(host) as Arc<dyn AskHost>)
        .execute(NAME, arguments)
        .await
}

#[tokio::test]
async fn an_answer_carries_the_users_words_and_the_question_is_stated_whole() {
    let host = host(Reply::Words("Blue"));
    let result = call(
        &host,
        json!({"question": "Color?", "options": [{"label": "Blue", "description": "calm"}]}),
    )
    .await
    .unwrap();
    assert_eq!(result, json!("the user answered: Blue"));
    let seen = host.seen.lock().unwrap();
    assert_eq!(seen[0].question, "Color?");
    assert_eq!(seen[0].options[0].description, "calm");
    assert!(seen[0].allow_free_text);
}

#[tokio::test]
async fn a_dismissal_reads_cancelled_and_a_fault_is_a_failure() {
    let result = call(&host(Reply::Cancelled), json!({"question": "Q?"})).await;
    assert_eq!(result.unwrap(), json!("the user cancelled the question"));
    let error = call(&host(Reply::Fault("no window")), json!({"question": "Q?"}))
        .await
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("could not ask the user: no window")
    );
}

#[tokio::test]
async fn free_text_off_needs_options_and_the_bounds_hold() {
    let host = host(Reply::Words("x"));
    for arguments in [
        json!({"question": "Q?", "allowFreeText": false}),
        json!({"question": "q".repeat(1001)}),
        json!({"question": "Q?", "options": (0..7).map(|n| json!({"label": n.to_string()})).collect::<Vec<_>>()}),
        json!({"question": "Q?", "options": [{"label": "l".repeat(101)}]}),
        json!([]),
    ] {
        assert!(call(&host, arguments.clone()).await.is_err(), "{arguments}");
    }
    assert!(host.seen.lock().unwrap().is_empty(), "nothing was sent");
}

#[tokio::test]
async fn a_long_answer_is_cut_on_a_character_boundary() {
    let long: &'static str = Box::leak("é".repeat(10_000).into_boxed_str());
    let result = call(&host(Reply::Words(long)), json!({"question": "Q?"}))
        .await
        .unwrap();
    let text = result.as_str().unwrap();
    assert!(text.len() <= 8 * 1024 + 32, "{}", text.len());
}

#[tokio::test(start_paused = true)]
async fn an_unanswered_question_times_out() {
    let tool = AskTool::waiting(
        host(Reply::Never) as Arc<dyn AskHost>,
        Duration::from_secs(5),
    );
    let error = tool
        .execute(NAME, json!({"question": "Q?"}))
        .await
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("did not answer within 5 seconds")
    );
}

#[test]
fn the_definition_is_short_and_asks_no_approval() {
    let tool = definition();
    assert!(tool.description.len() <= 240);
    assert!(tool.read_only && !tool.effect.requires_approval);
}
