//! The images an operator's message carries ride that turn's user message, and
//! a provider that cannot send them refuses the turn before any request.

use async_trait::async_trait;
use saya_agent::{
    AgentError, AgentLimits, AgentRequest, AgentRunControl, AllowReadOnlyApproval, AnsweringLimits,
    CancellationToken, ChatProvider, ChatRequest, ChatResponse, ImageBlock, NoopEventSink,
    ProviderError, ProviderEvent, ProviderStream, ToolError, ToolExecutor, run_agent_with_control,
};
use std::sync::{Arc, Mutex};

struct Provider {
    carries: bool,
    requests: Arc<Mutex<Vec<ChatRequest>>>,
}

#[async_trait]
impl ChatProvider for Provider {
    fn name(&self) -> &str {
        "recording-test"
    }
    fn carries_user_images(&self) -> bool {
        self.carries
    }
    async fn complete(&self, _: ChatRequest) -> Result<ChatResponse, ProviderError> {
        unreachable!("the loop streams")
    }
    async fn stream(
        &self,
        request: ChatRequest,
        _: CancellationToken,
    ) -> Result<ProviderStream, ProviderError> {
        self.requests.lock().unwrap().push(request);
        let events: Vec<Result<ProviderEvent, ProviderError>> = vec![
            Ok(ProviderEvent::TextDelta("seen".into())),
            Ok(ProviderEvent::Done),
        ];
        Ok(Box::pin(futures_util::stream::iter(events)))
    }
}

struct NoTools;

#[async_trait]
impl ToolExecutor for NoTools {
    async fn execute(&self, _: &str, _: serde_json::Value) -> Result<serde_json::Value, ToolError> {
        unreachable!("no tool is called")
    }
}

fn image() -> ImageBlock {
    ImageBlock {
        media_type: "image/png".into(),
        data_base64: "AAAA".into(),
    }
}

async fn run(
    carries: bool,
    images: Vec<ImageBlock>,
) -> (
    Result<saya_agent::AgentOutput, AgentError>,
    Vec<ChatRequest>,
) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let provider = Provider {
        carries,
        requests: Arc::clone(&requests),
    };
    let request = AgentRequest {
        prompt: "look".into(),
        profile_names: Vec::new(),
        model: "m".into(),
        system_prompt: None,
        history: Vec::new(),
        context_blocks: Vec::new(),
    };
    let approval = AllowReadOnlyApproval;
    let sink = NoopEventSink;
    let control = AgentRunControl::new(
        AgentLimits::default(),
        AnsweringLimits::default(),
        &approval,
        &sink,
        CancellationToken::new(),
    )
    .with_user_images(images);
    let result = run_agent_with_control(&provider, &NoTools, request, Vec::new(), control).await;
    let seen = requests.lock().unwrap().clone();
    (result, seen)
}

#[tokio::test]
async fn the_images_ride_the_turns_user_message_only() {
    let (result, seen) = run(true, vec![image()]).await;
    result.expect("the turn runs");
    let user = seen[0]
        .messages
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .unwrap();
    assert_eq!(user.images, vec![image()]);
    assert!(
        seen[0]
            .messages
            .iter()
            .filter(|m| !m.images.is_empty())
            .count()
            == 1,
        "exactly one message carries the image"
    );
}

#[tokio::test]
async fn a_turn_with_no_images_carries_none() {
    let (result, seen) = run(true, Vec::new()).await;
    result.expect("the turn runs");
    assert!(seen[0].messages.iter().all(|m| m.images.is_empty()));
}

#[tokio::test]
async fn a_provider_that_cannot_send_images_refuses_before_any_request() {
    let (result, seen) = run(false, vec![image()]).await;
    let error = result.expect_err("refused").to_string();
    assert!(error.contains("recording-test"), "{error}");
    assert!(error.contains("image"), "{error}");
    assert!(seen.is_empty(), "nothing was sent");
}
