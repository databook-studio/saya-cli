//! `ToolCompleted` carries what the call printed, for the step detail only.
//!
//! The text is redacted and cut to a few lines and bytes (head and tail around
//! a cut marker). The model's own tool result and every request body stay
//! exactly as they were: the second test pins the whole request sequence of a
//! scripted run against a recorded copy.

use async_trait::async_trait;
use saya_agent::{
    AgentEvent, AgentEventSink, AgentLimits, AgentRequest, ApprovalDecider, ChatProvider,
    ChatRequest, ChatResponse, LocalStateEffect, ProviderEvent, ToolCall, ToolConcurrency,
    ToolDefinition, ToolEffect, ToolError, ToolExecutor, run_agent_with_sink,
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

const MAX_BYTES: usize = 4096;
const MAX_LINES: usize = 40;

/// Issues one `shell` call, then answers; records every request it receives.
struct Scripted {
    turn: Mutex<u32>,
    requests: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl ChatProvider for Scripted {
    fn name(&self) -> &str {
        "scripted"
    }
    async fn complete(&self, _: ChatRequest) -> Result<ChatResponse, saya_agent::ProviderError> {
        unreachable!("stream path is used")
    }
    async fn stream(
        &self,
        request: ChatRequest,
        _: saya_agent::CancellationToken,
    ) -> Result<saya_agent::ProviderStream, saya_agent::ProviderError> {
        self.requests
            .lock()
            .unwrap()
            .push(serde_json::to_string(&request).unwrap());
        let first = std::mem::replace(&mut *self.turn.lock().unwrap(), 1) == 0;
        let events = if first {
            let call = ToolCall {
                id: "c1".into(),
                name: "shell".into(),
                arguments: json!({"command": "make test"}),
            };
            vec![
                Ok(ProviderEvent::ToolCalls(vec![call])),
                Ok(ProviderEvent::Done),
            ]
        } else {
            vec![
                Ok(ProviderEvent::TextDelta("done".into())),
                Ok(ProviderEvent::Done),
            ]
        };
        Ok(Box::pin(futures_util::stream::iter(events)))
    }
}

struct Shell(Value);

#[async_trait]
impl ToolExecutor for Shell {
    async fn execute(&self, _: &str, _: Value) -> Result<Value, ToolError> {
        Ok(self.0.clone())
    }
}

struct Sink(Arc<Mutex<Vec<AgentEvent>>>);

#[async_trait]
impl AgentEventSink for Sink {
    async fn emit(&self, event: AgentEvent) {
        self.0.lock().unwrap().push(event);
    }
}

struct Yes;

#[async_trait]
impl ApprovalDecider for Yes {
    async fn approve(&self, _: &ToolDefinition, _: &Value) -> bool {
        true
    }
}

fn shell_tool() -> ToolDefinition {
    ToolDefinition {
        name: "shell".into(),
        description: "run a command".into(),
        read_only: true,
        parameters: json!({"type":"object"}),
        effect: ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: false,
            local_state: LocalStateEffect::None,
        },
        concurrency: ToolConcurrency::Serial,
        completion: None,
    }
}

/// Runs the scripted turn; returns the completion's output and every request body.
async fn run(result: Value) -> (Option<String>, Vec<String>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let provider = Scripted {
        turn: Mutex::new(0),
        requests: requests.clone(),
    };
    let request = AgentRequest {
        prompt: "run the tests".into(),
        profile_names: vec!["analytics".into()],
        model: "mock-model".into(),
        system_prompt: None,
        history: Vec::new(),
        context_blocks: Vec::new(),
    };
    run_agent_with_sink(
        &provider,
        &Shell(result),
        request,
        vec![shell_tool()],
        AgentLimits::default(),
        &Yes,
        &Sink(events.clone()),
        saya_agent::CancellationToken::new(),
    )
    .await
    .expect("run completes");
    let output = events.lock().unwrap().iter().find_map(|event| match event {
        AgentEvent::ToolCompleted { output, .. } => Some(output.clone()),
        _ => None,
    });
    let bodies = requests.lock().unwrap().clone();
    (output.expect("a ToolCompleted was emitted"), bodies)
}

fn long_result() -> Value {
    let stdout = (1..=200)
        .map(|n| format!("line {n:03} {}", "x".repeat(90)))
        .collect::<Vec<_>>()
        .join("\n");
    json!({
        "exit_code": 1,
        "stdout": stdout,
        "stderr": "boom password=hunter2 end",
        "sandboxed": false,
    })
}

#[tokio::test]
async fn completion_carries_the_calls_output_cut_to_head_and_tail() {
    let (output, _) = run(long_result()).await;
    let output = output.expect("the call printed, so the event carries it");
    assert!(output.len() <= MAX_BYTES, "{} bytes", output.len());
    assert!(
        output.lines().count() <= MAX_LINES + 2,
        "{} lines",
        output.lines().count()
    );
    assert!(output.starts_with("line 001 "), "head kept: {output}");
    assert!(output.contains("line 200 "), "tail kept: {output}");
    assert!(!output.contains("line 100 "), "the middle is cut: {output}");
    assert!(output.contains("cut"), "a cut marker says so: {output}");
    assert!(output.contains("boom"), "stderr is shown: {output}");
    assert!(!output.contains("hunter2"), "redacted: {output}");
}

#[tokio::test]
async fn a_short_output_is_carried_whole_and_silence_carries_none() {
    let short = json!({"exit_code": 0, "stdout": "ok\nall 3 passed\n", "stderr": ""});
    let (output, _) = run(short).await;
    assert_eq!(output.as_deref(), Some("ok\nall 3 passed"));
    let (output, _) = run(json!({"exit_code": 0, "stdout": "", "stderr": ""})).await;
    assert_eq!(output, None);
}

/// The request bodies of the scripted run, as recorded before the event
/// carried output: the model's tool result and every byte around it are
/// unchanged.
#[tokio::test]
async fn request_bodies_are_byte_identical_to_the_recorded_run() {
    let (_, bodies) = run(long_result()).await;
    let recorded = include_str!("step_output/requests.json");
    let recorded: Vec<String> = serde_json::from_str(recorded).expect("recorded bodies parse");
    assert_eq!(bodies.len(), recorded.len(), "turn count");
    for (turn, (now, then)) in bodies.iter().zip(&recorded).enumerate() {
        assert_eq!(now, then, "request body of turn {turn}");
    }
}
