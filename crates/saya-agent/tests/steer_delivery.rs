//! A steering message sent while a turn runs reaches the model at the next
//! safe point, exactly once, and the loop says it was delivered.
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
fn start(mailbox: AgentMailbox) -> Run {
    start_with_requests(mailbox, 3)
}
fn start_with_requests(mailbox: AgentMailbox, requests: u64) -> Run {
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
            .with_mailbox(mailbox);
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
            AgentEvent::Steered { count } => Some(*count),
            _ => None,
        })
        .collect()
}

fn steered_count(messages: &[ChatMessage], text: &str) -> usize {
    messages
        .iter()
        .filter(|m| m.role == "user" && m.content == text)
        .count()
}

#[tokio::test]
async fn steer_sent_during_a_tool_call_is_in_the_next_request_once() {
    let (steering, mailbox) = agent_mailbox();
    let run = start(mailbox);
    tokio::time::timeout(Duration::from_secs(2), run.tools.entered.notified())
        .await
        .unwrap();
    steering.send("use the orders table").unwrap();
    run.tools.release.notify_one();
    let output = tokio::time::timeout(Duration::from_secs(2), run.task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(output.answer, "finished");
    let requests = run.provider.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(steered_count(&requests[0], "use the orders table"), 0);
    assert_eq!(steered_count(&requests[1], "use the orders table"), 1);
    let at = |role: &str| requests[1].iter().position(|m| m.role == role);
    let steer_at = requests[1]
        .iter()
        .position(|m| m.content == "use the orders table")
        .unwrap();
    let tool_at = at("tool").expect("the tool result is in the next request");
    assert!(tool_at < steer_at, "the steer follows the tool results");
    assert_eq!(delivered(&run.events), vec![1]);
}

#[tokio::test]
async fn steer_sent_after_the_final_request_is_not_delivered() {
    let (steering, mailbox) = agent_mailbox();
    let run = start(mailbox);
    tokio::time::timeout(Duration::from_secs(2), run.tools.entered.notified())
        .await
        .unwrap();
    run.tools.release.notify_one();
    // The final answer is on its way: wait for the loop to end, then steer.
    tokio::time::timeout(Duration::from_secs(2), run.task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(steering.send("too late"), Err(SteeringError::Closed));
    let requests = run.provider.requests.lock().unwrap();
    assert!(requests.iter().all(|r| steered_count(r, "too late") == 0));
    assert!(delivered(&run.events).is_empty());
}

#[tokio::test]
async fn several_steers_arrive_together_in_order() {
    let (steering, mailbox) = agent_mailbox();
    let run = start(mailbox);
    tokio::time::timeout(Duration::from_secs(2), run.tools.entered.notified())
        .await
        .unwrap();
    steering.send("first").unwrap();
    steering.send("second").unwrap();
    run.tools.release.notify_one();
    tokio::time::timeout(Duration::from_secs(2), run.task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let requests = run.provider.requests.lock().unwrap();
    let texts: Vec<_> = requests[1]
        .iter()
        .filter(|m| m.role == "user" && (m.content == "first" || m.content == "second"))
        .map(|m| m.content.as_str())
        .collect();
    assert_eq!(texts, ["first", "second"]);
    assert_eq!(delivered(&run.events), vec![2]);
}

#[tokio::test]
async fn steer_is_not_reported_when_the_next_request_is_stopped_by_budget() {
    let (steering, mailbox) = agent_mailbox();
    let run = start_with_requests(mailbox, 1);
    tokio::time::timeout(Duration::from_secs(2), run.tools.entered.notified())
        .await
        .unwrap();
    steering.send("use the orders table").unwrap();
    run.tools.release.notify_one();
    let _ = tokio::time::timeout(Duration::from_secs(2), run.task)
        .await
        .unwrap()
        .unwrap();
    let requests = run.provider.requests.lock().unwrap();
    assert_eq!(requests.len(), 1, "the budget stopped the second request");
    assert_eq!(steered_count(&requests[0], "use the orders table"), 0);
    assert!(
        delivered(&run.events).is_empty(),
        "no request carried the steer, so it must stay undelivered"
    );
}
