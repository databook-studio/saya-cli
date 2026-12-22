//! Scripted providers and a recording sink for the route tests.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use saya_agent::{
    AgentError, AgentEvent, AgentEventSink, AgentLimits, AgentRequest, AllowReadOnlyApproval,
    CancellationToken, ChatMessage, ChatProvider, ChatRequest, ChatResponse, ProviderError,
    RouteMember, RouteReason, ToolCall, ToolDefinition, ToolError, ToolExecutor,
    run_agent_with_sink,
};

/// What a scripted member answers on each call, in order; the last repeats.
#[derive(Clone)]
pub enum Step {
    Fail(ProviderError),
    Answer(&'static str),
    /// A tool call by name with fixed arguments.
    Call(&'static str),
}

pub struct Scripted {
    name: &'static str,
    steps: Mutex<Vec<Step>>,
    seen: Arc<Mutex<Vec<String>>>,
}

pub fn scripted(name: &'static str, steps: Vec<Step>) -> (Box<Scripted>, Arc<Mutex<Vec<String>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let provider = Box::new(Scripted {
        name,
        steps: Mutex::new(steps),
        seen: Arc::clone(&seen),
    });
    (provider, seen)
}

#[async_trait]
impl ChatProvider for Scripted {
    fn name(&self) -> &str {
        self.name
    }
    fn retry_delays(&self) -> Vec<Duration> {
        vec![Duration::from_millis(1); 2]
    }
    async fn complete(&self, request: ChatRequest) -> Result<ChatResponse, ProviderError> {
        self.seen.lock().unwrap().push(request.model);
        let mut steps = self.steps.lock().unwrap();
        let step = if steps.len() > 1 {
            steps.remove(0)
        } else {
            steps[0].clone()
        };
        match step {
            Step::Fail(error) => Err(error),
            Step::Answer(text) => Ok(ChatResponse::new(ChatMessage::text("assistant", text))),
            Step::Call(name) => Ok(ChatResponse::new(ChatMessage {
                tool_calls: vec![ToolCall {
                    id: format!("call-{}", self.seen.lock().unwrap().len()),
                    name: name.into(),
                    arguments: serde_json::json!({"arg": 1}),
                }],
                ..ChatMessage::text("assistant", "")
            })),
        }
    }
}

pub fn member(
    label: &str,
    model: &str,
    steps: Vec<Step>,
) -> (RouteMember, Arc<Mutex<Vec<String>>>) {
    let (provider, seen) = scripted("scripted", steps);
    (
        RouteMember::new(
            Some(label.into()),
            "scripted".into(),
            model.into(),
            provider,
        ),
        seen,
    )
}

pub fn request() -> AgentRequest {
    AgentRequest {
        prompt: "go".into(),
        profile_names: Vec::new(),
        model: "primary-model".into(),
        system_prompt: None,
        history: Vec::new(),
        context_blocks: Vec::new(),
    }
}

pub struct NoTools;
#[async_trait]
impl ToolExecutor for NoTools {
    async fn execute(
        &self,
        name: &str,
        _: serde_json::Value,
    ) -> Result<serde_json::Value, ToolError> {
        match name {
            "flaky" => Err(ToolError::SchemaDiscoveryFailed("flaky failed".into())),
            _ => Ok(serde_json::json!({"ok": true})),
        }
    }
}

#[derive(Default)]
pub struct Recording(pub Mutex<Vec<AgentEvent>>);
#[async_trait]
impl AgentEventSink for Recording {
    async fn emit(&self, event: AgentEvent) {
        self.0.lock().unwrap().push(event);
    }
}

pub async fn run(
    provider: &dyn ChatProvider,
    sink: &Recording,
) -> Result<saya_agent::AgentOutput, AgentError> {
    run_with(provider, sink, Vec::new(), AgentLimits::default()).await
}

pub async fn run_with(
    provider: &dyn ChatProvider,
    sink: &Recording,
    definitions: Vec<ToolDefinition>,
    limits: AgentLimits,
) -> Result<saya_agent::AgentOutput, AgentError> {
    run_agent_with_sink(
        provider,
        &NoTools,
        request(),
        definitions,
        limits,
        &AllowReadOnlyApproval,
        sink,
        CancellationToken::new(),
    )
    .await
}

/// A read-only tool the model can call by name.
pub fn tool(name: &str) -> ToolDefinition {
    ToolDefinition {
        name: name.into(),
        description: "a test tool".into(),
        read_only: true,
        parameters: serde_json::json!({"type": "object"}),
        effect: saya_agent::ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: false,
            local_state: saya_agent::LocalStateEffect::None,
        },
        concurrency: saya_agent::ToolConcurrency::Serial,
        completion: None,
    }
}

pub fn route_changes(sink: &Recording) -> Vec<(RouteReason, Option<String>, String)> {
    sink.0
        .lock()
        .unwrap()
        .iter()
        .filter_map(|event| match event {
            AgentEvent::ModelRouteChanged { change } => {
                Some((change.reason, change.label.clone(), change.model.clone()))
            }
            _ => None,
        })
        .collect()
}
