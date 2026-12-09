//! A background helper's result queued while a turn runs reaches the model at
//! the next safe point, exactly once, and only a request that was accepted
//! reports it delivered.
use async_trait::async_trait;
use saya_agent::*;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;
use tokio::sync::Notify;

#[derive(Default)]
struct Provider {
    calls: AtomicUsize,
    requests: Mutex<Vec<Vec<ChatMessage>>>,
}
#[async_trait]
impl ChatProvider for Provider {
    fn name(&self) -> &str {
        "steer-fixture"
    }
    async fn complete(&self, _: ChatRequest) -> Result<ChatResponse, ProviderError> {
        unreachable!()
    }
    async fn stream(
        &self,
        request: ChatRequest,
        _: CancellationToken,
    ) -> Result<ProviderStream, ProviderError> {
        self.requests.lock().unwrap().push(request.messages);
        let events = if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
            vec![
                ProviderEvent::ToolCalls(vec![ToolCall {
                    id: "read-1".into(),
                    name: "read".into(),
                    arguments: serde_json::json!({}),
                }]),
                ProviderEvent::Done,
            ]
        } else {
            vec![
                ProviderEvent::TextDelta("finished".into()),
                ProviderEvent::Done,
            ]
        };
        Ok(Box::pin(futures_util::stream::iter(
            events.into_iter().map(Ok),
        )))
    }
}

#[derive(Default)]
struct Tools {
    entered: Notify,
    release: Notify,
}
#[async_trait]
impl ToolExecutor for Tools {
    async fn execute(&self, _: &str, _: serde_json::Value) -> Result<serde_json::Value, ToolError> {
        self.entered.notify_one();
        self.release.notified().await;
        Ok(serde_json::json!({"value": 7}))
    }
}

#[derive(Default)]
struct Events(Mutex<Vec<AgentEvent>>);
#[async_trait]
impl AgentEventSink for Events {
    async fn emit(&self, event: AgentEvent) {
        self.0.lock().unwrap().push(event);
    }
}

fn definitions() -> Vec<ToolDefinition> {
    vec![ToolDefinition {
        name: "read".into(),
        description: "read fixture".into(),
        read_only: true,
        parameters: serde_json::json!({"type":"object"}),
        effect: ToolEffect {
            database_data: false,
            external_side_effect: false,
            requires_approval: false,
            local_state: LocalStateEffect::Read,
        },
        concurrency: ToolConcurrency::Serial,
        completion: None,
    }]
}

struct Run {
    provider: Arc<Provider>,
    tools: Arc<Tools>,
    events: Arc<Events>,
    task: tokio::task::JoinHandle<Result<AgentOutput, AgentError>>,
}
fn start(results: BackgroundResults) -> Run {
    start_with_requests(results, 3)
}
fn start_with_requests(results: BackgroundResults, requests: u64) -> Run {
    let provider = Arc::new(Provider::default());
    let tools = Arc::new(Tools::default());
    let events = Arc::new(Events::default());
    let task = {
        let (provider, tools, events) = (provider.clone(), tools.clone(), events.clone());
        tokio::spawn(async move {
            let request = AgentRequest {
                prompt: "inspect".into(),
                profile_names: vec![],
                model: "fixture".into(),
                system_prompt: None,
                history: vec![],
                context_blocks: vec![],
            };
            let control = AgentRunControl::new(
                AgentLimits {
                    max_turns: Some(3),
                    ..AgentLimits::default()
                },
                AnsweringLimits {
                    max_requests: Some(requests),
                    max_tool_calls: Some(2),
                    max_reported_tokens: None,
                },
                &AllowReadOnlyApproval,
                events.as_ref(),
                CancellationToken::new(),
            )
            .with_background_results(results);
            run_agent_with_control(
                provider.as_ref(),
                tools.as_ref(),
                request,
                definitions(),
                control,
            )
            .await
        })
    };
    Run {
        provider,
        tools,
        events,
        task,
    }
}
fn delivered(events: &Events) -> Vec<u32> {
    events
        .0
        .lock()
        .unwrap()
        .iter()
        .filter_map(|event| match event {
            AgentEvent::BackgroundDelivered { count } => Some(*count),
            _ => None,
        })
        .collect()
}

fn result(agent: &str, body: &str) -> BackgroundResult {
    BackgroundResult {
        agent: agent.into(),
        kind: "explore".into(),
        outcome: BackgroundOutcome::Done,
        body: body.into(),
    }
}

fn carrying(messages: &[ChatMessage], needle: &str) -> usize {
    messages
        .iter()
        .filter(|m| m.role == "user" && m.content.contains(needle))
        .count()
}

async fn finish(run: Run) -> Result<AgentOutput, AgentError> {
    tokio::time::timeout(Duration::from_secs(2), run.task)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn a_result_queued_during_a_tool_call_is_in_the_next_request_once() {
    let results = BackgroundResults::default();
    let run = start(results.clone());
    tokio::time::timeout(Duration::from_secs(2), run.tools.entered.notified())
        .await
        .unwrap();
    results.set_turn(4);
    results.push(result("helper-2", "{\"summary\":\"found it\"}"));
    run.tools.release.notify_one();
    let provider = run.provider.clone();
    let events = run.events.clone();
    assert_eq!(finish(run).await.unwrap().answer, "finished");
    let requests = provider.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(carrying(&requests[0], "helper-2"), 0);
    assert_eq!(carrying(&requests[1], "helper-2"), 1);
    let text = &requests[1]
        .iter()
        .find(|m| m.content.contains("helper-2"))
        .unwrap()
        .content;
    assert!(
        text.starts_with(
            "[background helper helper-2 \u{b7} explore \u{b7} done \u{b7} read at turn 4]\n"
        ),
        "{text}"
    );
    assert!(text.contains("found it"));
    let tool_at = requests[1].iter().position(|m| m.role == "tool").unwrap();
    let result_at = requests[1]
        .iter()
        .position(|m| m.content.contains("helper-2"))
        .unwrap();
    assert!(tool_at < result_at, "the result follows the tool results");
    assert_eq!(delivered(&events), vec![1]);
    assert!(
        !results.has_unread(),
        "a delivered result is not queued again"
    );
}

#[tokio::test]
async fn a_result_is_not_reported_when_the_next_request_is_stopped_by_budget() {
    let results = BackgroundResults::default();
    let run = start_with_requests(results.clone(), 1);
    tokio::time::timeout(Duration::from_secs(2), run.tools.entered.notified())
        .await
        .unwrap();
    results.push(result("helper-2", "{}"));
    run.tools.release.notify_one();
    let provider = run.provider.clone();
    let events = run.events.clone();
    let _ = finish(run).await;
    assert_eq!(provider.requests.lock().unwrap().len(), 1);
    assert!(delivered(&events).is_empty(), "no request carried it");
    assert!(
        results.len() == 1,
        "an undelivered result stays queued for the next run"
    );
}

#[tokio::test]
async fn an_undelivered_result_is_sent_by_the_next_run() {
    let results = BackgroundResults::default();
    results.push(result("helper-3", "{}"));
    let run = start(results.clone());
    tokio::time::timeout(Duration::from_secs(2), run.tools.entered.notified())
        .await
        .unwrap();
    run.tools.release.notify_one();
    let provider = run.provider.clone();
    let events = run.events.clone();
    finish(run).await.unwrap();
    let requests = provider.requests.lock().unwrap();
    assert_eq!(carrying(&requests[0], "helper-3"), 1, "first request");
    assert_eq!(
        carrying(&requests[1], "helper-3"),
        1,
        "history carries it on"
    );
    assert_eq!(delivered(&events), vec![1], "reported once");
    assert!(results.is_empty());
}

#[test]
fn the_queue_holds_eight_and_names_what_it_dropped() {
    let results = BackgroundResults::default();
    for n in 0..9 {
        results.push(result(&format!("helper-{n}"), "{}"));
    }
    assert_eq!(results.len(), 9, "eight results and one drop notice");
    let mut messages = Vec::new();
    assert_eq!(results.deliver(&mut messages), 9);
    assert!(
        messages[0]
            .content
            .contains("result dropped, see the panel")
    );
    assert!(messages[0].content.contains("helper-0"));
    assert!(messages[1].content.contains("helper-1"));
    assert!(messages[8].content.contains("helper-8"));
    assert_eq!(results.confirm(), 9);
    assert!(results.is_empty());
}

#[test]
fn clearing_drops_every_queued_result() {
    let results = BackgroundResults::default();
    results.push(result("helper-1", "{}"));
    results.push(result("helper-2", "{}"));
    assert_eq!(results.clear(), 2);
    assert!(results.is_empty());
    assert_eq!(results.clear(), 0);
}
