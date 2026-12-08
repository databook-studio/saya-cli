//! A steer that lands while the model is writing its final answer is the next
//! request's, not a turn of its own: the loop reads the mailbox once more before
//! it ends the turn.

use async_trait::async_trait;
use saya_agent::*;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;
use tokio::sync::{Mutex, Notify};

struct Provider {
    calls: AtomicUsize,
    requests: Mutex<Vec<Vec<ChatMessage>>>,
    streaming: Notify,
    release: Notify,
}

#[async_trait]
impl ChatProvider for Provider {
    fn name(&self) -> &str {
        "steering-final-fixture"
    }
    async fn complete(&self, _: ChatRequest) -> Result<ChatResponse, ProviderError> {
        unreachable!()
    }
    async fn stream(
        &self,
        request: ChatRequest,
        _: CancellationToken,
    ) -> Result<ProviderStream, ProviderError> {
        self.requests.lock().await.push(request.messages);
        let first = self.calls.fetch_add(1, Ordering::SeqCst) == 0;
        if first {
            self.streaming.notify_one();
            self.release.notified().await;
        }
        let text = if first {
            "first answer"
        } else {
            "second answer"
        };
        Ok(Box::pin(futures_util::stream::iter(
            [ProviderEvent::TextDelta(text.into()), ProviderEvent::Done]
                .into_iter()
                .map(Ok),
        )))
    }
}

struct NoTools;
#[async_trait]
impl ToolExecutor for NoTools {
    async fn execute(&self, _: &str, _: serde_json::Value) -> Result<serde_json::Value, ToolError> {
        unreachable!()
    }
}

#[tokio::test]
async fn a_steer_during_the_final_answer_is_answered_in_the_same_turn() {
    let provider = Arc::new(Provider {
        calls: AtomicUsize::new(0),
        requests: Mutex::new(Vec::new()),
        streaming: Notify::new(),
        release: Notify::new(),
    });
    let (steering, mailbox) = agent_mailbox();
    let run = {
        let provider = Arc::clone(&provider);
        tokio::spawn(async move {
            let control = AgentRunControl::new(
                AgentLimits::default(),
                AnsweringLimits::default(),
                &AllowReadOnlyApproval,
                &NoopEventSink,
                CancellationToken::new(),
            )
            .with_mailbox(mailbox);
            let request = AgentRequest {
                prompt: "explain".into(),
                profile_names: vec![],
                model: "fixture".into(),
                system_prompt: None,
                history: vec![],
                context_blocks: vec![],
            };
            run_agent_with_control(provider.as_ref(), &NoTools, request, vec![], control).await
        })
    };
    tokio::time::timeout(Duration::from_secs(2), provider.streaming.notified())
        .await
        .unwrap();
    steering.send("also answer in French").unwrap();
    provider.release.notify_one();
    let output = tokio::time::timeout(Duration::from_secs(2), run)
        .await
        .unwrap()
        .unwrap()
        .unwrap();

    assert_eq!(output.answer, "second answer");
    let requests = provider.requests.lock().await;
    assert_eq!(requests.len(), 2, "the steer made a second request");
    assert!(
        requests[1]
            .iter()
            .any(|m| m.role == "user" && m.content == "also answer in French"),
        "the second request carries the steer"
    );
}
