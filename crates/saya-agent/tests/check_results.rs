//! The configured check's result reaches the model at the loop's next safe
//! point: once per run of edits, never when it passes from a clean state, and
//! never in a loop the model cannot leave.
use async_trait::async_trait;
use saya_agent::*;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

fn run(exit: i32, output: &str) -> CheckRun {
    CheckRun {
        program: "cargo".into(),
        exit_code: Some(exit),
        timed_out: false,
        cancelled: false,
        elapsed: Duration::from_millis(4200),
        output: output.into(),
    }
}

/// A runner that answers from a script, then repeats its last answer.
struct Script {
    runs: AtomicUsize,
    answers: Mutex<Vec<Option<CheckRun>>>,
}

fn script(answers: Vec<Option<CheckRun>>) -> Arc<Script> {
    Arc::new(Script {
        runs: AtomicUsize::new(0),
        answers: Mutex::new(answers),
    })
}

#[async_trait]
impl CheckRunner for Script {
    async fn run(&self, _: &CancellationToken) -> Option<CheckRun> {
        let at = self.runs.fetch_add(1, Ordering::SeqCst);
        let answers = self.answers.lock().unwrap();
        answers[at.min(answers.len() - 1)].clone()
    }
}

fn setup(script: &Arc<Script>) -> (CheckResults, BackgroundResults) {
    let queue = BackgroundResults::default();
    (CheckResults::new(script.clone(), queue.clone()), queue)
}

fn read(queue: &BackgroundResults) -> Vec<String> {
    let mut messages = Vec::new();
    queue.deliver(&mut messages);
    queue.confirm();
    messages.into_iter().map(|m| m.content).collect()
}

async fn poll(checks: &CheckResults) {
    checks.mark_dirty();
    checks.poll(&CancellationToken::new()).await;
}

#[tokio::test]
async fn a_failing_check_is_delivered_once_with_its_header_and_output() {
    let runner = script(vec![Some(run(1, "error[E0308]: mismatched types"))]);
    let (checks, queue) = setup(&runner);
    poll(&checks).await;
    let messages = read(&queue);
    assert_eq!(messages.len(), 1);
    assert!(
        messages[0].starts_with("[check \u{b7} untrusted tool output] cargo exit=1 in 4.2s\n"),
        "{}",
        messages[0]
    );
    assert!(messages[0].contains("mismatched types"));
    // Nothing is dirty any more: polling again runs nothing.
    checks.poll(&CancellationToken::new()).await;
    assert_eq!(runner.runs.load(Ordering::SeqCst), 1);
    assert!(read(&queue).is_empty());
}

#[tokio::test]
async fn ten_edits_cost_one_check() {
    let runner = script(vec![Some(run(1, "boom"))]);
    let (checks, queue) = setup(&runner);
    for _ in 0..10 {
        checks.mark_dirty();
    }
    checks.poll(&CancellationToken::new()).await;
    assert_eq!(runner.runs.load(Ordering::SeqCst), 1);
    assert_eq!(read(&queue).len(), 1);
}

#[tokio::test]
async fn nothing_edited_means_no_check() {
    let runner = script(vec![Some(run(1, "boom"))]);
    let (checks, queue) = setup(&runner);
    checks.poll(&CancellationToken::new()).await;
    assert_eq!(runner.runs.load(Ordering::SeqCst), 0);
    assert!(read(&queue).is_empty());
}

#[tokio::test]
async fn a_pass_from_a_clean_state_is_silent_and_a_pass_after_a_failure_is_one_line() {
    let runner = script(vec![
        Some(run(0, "")),
        Some(run(1, "boom")),
        Some(run(0, "")),
    ]);
    let (checks, queue) = setup(&runner);
    poll(&checks).await;
    assert!(read(&queue).is_empty(), "clean pass says nothing");
    poll(&checks).await;
    assert_eq!(read(&queue).len(), 1);
    poll(&checks).await;
    let messages = read(&queue);
    assert_eq!(messages.len(), 1);
    assert!(
        messages[0].contains("passed") && !messages[0].contains('\n'),
        "{}",
        messages[0]
    );
}

#[tokio::test]
async fn an_identical_failure_is_shortened_then_stops_the_check_for_the_run() {
    let runner = script(vec![Some(run(1, "same failure"))]);
    let (checks, queue) = setup(&runner);
    poll(&checks).await;
    let first = read(&queue);
    assert!(first[0].contains("same failure"));
    poll(&checks).await;
    let second = read(&queue);
    assert!(
        !second[0].contains("same failure") && second[0].contains("unchanged"),
        "{}",
        second[0]
    );
    poll(&checks).await;
    let third = read(&queue);
    assert!(
        third[0].contains("3 times") && third[0].contains("not run again"),
        "{}",
        third[0]
    );
    assert_eq!(runner.runs.load(Ordering::SeqCst), 3);
    for _ in 0..4 {
        poll(&checks).await;
    }
    assert_eq!(runner.runs.load(Ordering::SeqCst), 3, "the guard holds");
    assert!(read(&queue).is_empty(), "and says so only once");
}

#[tokio::test]
async fn a_changed_failure_resets_the_repeat_count() {
    let outputs = ["a", "a", "b", "b", "a"];
    let runner = script(outputs.iter().map(|o| Some(run(1, o))).collect());
    let (checks, queue) = setup(&runner);
    for _ in outputs {
        poll(&checks).await;
    }
    assert_eq!(runner.runs.load(Ordering::SeqCst), 5, "no three in a row");
    assert!(read(&queue).iter().all(|m| !m.contains("not run again")));
}

#[tokio::test]
async fn a_run_holds_at_most_five_checks_and_says_so_once() {
    let outputs: Vec<_> = (0..9)
        .map(|n| Some(run(1, &format!("failure {n}"))))
        .collect();
    let runner = script(outputs);
    let (checks, queue) = setup(&runner);
    for _ in 0..9 {
        poll(&checks).await;
    }
    assert_eq!(runner.runs.load(Ordering::SeqCst), 5);
    let all = read(&queue).join("\n");
    assert_eq!(all.matches("5 checks").count(), 1, "{all}");
}

#[tokio::test]
async fn a_new_run_gets_a_fresh_guard() {
    let runner = script(vec![Some(run(1, "same"))]);
    let (checks, _queue) = setup(&runner);
    for _ in 0..4 {
        poll(&checks).await;
    }
    assert_eq!(runner.runs.load(Ordering::SeqCst), 3);
    checks.begin_run();
    poll(&checks).await;
    assert_eq!(runner.runs.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn a_cancelled_check_delivers_nothing_and_stays_owed() {
    let mut cancelled = run(1, "partial");
    cancelled.cancelled = true;
    let runner = script(vec![Some(cancelled), Some(run(1, "real"))]);
    let (checks, queue) = setup(&runner);
    poll(&checks).await;
    assert!(read(&queue).is_empty());
    checks.poll(&CancellationToken::new()).await;
    assert_eq!(runner.runs.load(Ordering::SeqCst), 2, "still dirty");
    assert_eq!(read(&queue).len(), 1);
}

#[tokio::test]
async fn a_refused_check_delivers_nothing_and_is_not_retried_until_the_next_edit() {
    let runner = script(vec![None]);
    let (checks, queue) = setup(&runner);
    poll(&checks).await;
    checks.poll(&CancellationToken::new()).await;
    assert_eq!(runner.runs.load(Ordering::SeqCst), 1);
    assert!(read(&queue).is_empty());
}

#[tokio::test]
async fn a_timed_out_check_says_so_in_its_header() {
    let mut slow = run(1, "");
    slow.exit_code = None;
    slow.timed_out = true;
    slow.elapsed = Duration::from_secs(60);
    let (checks, queue) = setup(&script(vec![Some(slow)]));
    poll(&checks).await;
    let text = read(&queue).remove(0);
    assert!(text.contains("timed out after 60.0s"), "{text}");
}

#[tokio::test]
async fn the_output_is_redacted_again_before_it_reaches_the_model() {
    let (checks, queue) = setup(&script(vec![Some(run(1, "password=hunter2hunter2"))]));
    poll(&checks).await;
    assert!(!read(&queue)[0].contains("hunter2hunter2"));
}

// The loop. An edit by a tool is checked at the boundary before the next
// request; an edit that lands while the model is answering is checked before
// the turn may end.

struct Provider {
    calls: AtomicUsize,
    requests: Mutex<Vec<Vec<ChatMessage>>>,
    /// Marks the run dirty while the first answer streams, as a helper's
    /// commit would.
    late_edit: Option<CheckResults>,
}
#[async_trait]
impl ChatProvider for Provider {
    fn name(&self) -> &str {
        "check-fixture"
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
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        let text = |t: &str| vec![ProviderEvent::TextDelta(t.into()), ProviderEvent::Done];
        let events = match (call, &self.late_edit) {
            (0, Some(checks)) => {
                checks.mark_dirty();
                text("done")
            }
            (0, None) => vec![
                ProviderEvent::ToolCalls(vec![ToolCall {
                    id: "edit-1".into(),
                    name: "edit".into(),
                    arguments: serde_json::json!({}),
                }]),
                ProviderEvent::Done,
            ],
            (1, None) => text("done"),
            _ => text("fixed"),
        };
        Ok(Box::pin(futures_util::stream::iter(
            events.into_iter().map(Ok),
        )))
    }
}

struct Editor(CheckResults);
#[async_trait]
impl ToolExecutor for Editor {
    async fn execute(&self, _: &str, _: serde_json::Value) -> Result<serde_json::Value, ToolError> {
        self.0.mark_dirty();
        Ok(serde_json::json!({"ok": true}))
    }
}

struct Silent;
#[async_trait]
impl AgentEventSink for Silent {
    async fn emit(&self, _: AgentEvent) {}
}

fn edit_tool() -> Vec<ToolDefinition> {
    vec![ToolDefinition {
        name: "edit".into(),
        description: "edit fixture".into(),
        read_only: false,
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

async fn drive(checks: CheckResults, late: bool) -> (Arc<Provider>, AgentOutput) {
    let provider = Arc::new(Provider {
        calls: AtomicUsize::new(0),
        requests: Mutex::default(),
        late_edit: late.then(|| checks.clone()),
    });
    let request = AgentRequest {
        prompt: "fix".into(),
        profile_names: vec![],
        model: "fixture".into(),
        system_prompt: None,
        history: vec![],
        context_blocks: vec![],
    };
    let control = AgentRunControl::new(
        AgentLimits {
            max_turns: Some(6),
            ..AgentLimits::default()
        },
        AnsweringLimits {
            max_requests: Some(6),
            max_tool_calls: Some(4),
            max_reported_tokens: None,
        },
        &AllowReadOnlyApproval,
        &Silent,
        CancellationToken::new(),
    )
    .with_check_results(checks.clone());
    let output = run_agent_with_control(
        provider.as_ref(),
        &Editor(checks),
        request,
        edit_tool(),
        control,
    )
    .await
    .unwrap();
    (provider, output)
}

fn carrying(provider: &Provider, needle: &str) -> Vec<usize> {
    let requests = provider.requests.lock().unwrap();
    requests
        .iter()
        .map(|r| {
            r.iter()
                .filter(|m| m.role == "user" && m.content.contains(needle))
                .count()
        })
        .collect()
}

#[tokio::test]
async fn a_tool_edit_is_checked_before_the_next_request() {
    let runner = script(vec![Some(run(1, "error: expected `;`"))]);
    let (checks, _queue) = setup(&runner);
    let (provider, output) = drive(checks, false).await;
    assert_eq!(output.answer, "done");
    assert_eq!(carrying(&provider, "expected `;`"), vec![0, 1]);
}

#[tokio::test]
async fn an_edit_landing_during_the_answer_is_checked_before_the_turn_ends() {
    let runner = script(vec![Some(run(1, "error: expected `;`"))]);
    let (checks, _queue) = setup(&runner);
    let (provider, output) = drive(checks, true).await;
    assert_eq!(
        output.answer, "fixed",
        "the failure bought one more request"
    );
    assert_eq!(carrying(&provider, "expected `;`"), vec![0, 1]);
}

#[tokio::test]
async fn a_passing_check_adds_no_request() {
    let runner = script(vec![Some(run(0, ""))]);
    let (checks, _queue) = setup(&runner);
    let (provider, output) = drive(checks, true).await;
    assert_eq!(output.answer, "done");
    assert_eq!(provider.requests.lock().unwrap().len(), 1);
    assert_eq!(runner.runs.load(Ordering::SeqCst), 1);
}
