#[cfg(feature = "databases")]
use async_trait::async_trait;
use saya_agent::ToolMetadata;
#[cfg(feature = "databases")]
use saya_agent::{AgentLimits, AllowReadOnlyApproval, ToolCall, run_agent};
#[cfg(feature = "databases")]
use saya_agent::{
    AgentRequest, ChatMessage, ChatProvider, ChatRequest, ChatResponse, ToolError, ToolExecutor,
};
#[cfg(feature = "databases")]
use std::sync::{Arc, Mutex};

#[cfg(feature = "databases")]
struct MockProvider {
    responses: Mutex<Vec<ChatResponse>>,
    requests: Arc<Mutex<Vec<serde_json::Value>>>,
}

#[cfg(feature = "databases")]
#[async_trait]
impl ChatProvider for MockProvider {
    fn name(&self) -> &str {
        "mock"
    }
    async fn complete(
        &self,
        request: ChatRequest,
    ) -> Result<ChatResponse, saya_agent::ProviderError> {
        self.requests
            .lock()
            .unwrap()
            .push(serde_json::to_value(request).unwrap());
        Ok(self.responses.lock().unwrap().remove(0))
    }
}

#[cfg(feature = "databases")]
struct SentinelExecutor;

#[cfg(feature = "databases")]
#[async_trait]
impl ToolExecutor for SentinelExecutor {
    async fn execute(&self, _: &str, _: serde_json::Value) -> Result<serde_json::Value, ToolError> {
        Ok(serde_json::json!({"rows":[["CLOUD_SENTINEL"]]}))
    }
}

#[cfg(feature = "databases")]
fn request() -> AgentRequest {
    AgentRequest {
        prompt: "show data".into(),
        profile_names: vec!["analytics".into()],
        model: "model".into(),
        system_prompt: None,
        history: Vec::new(),
        context_blocks: Vec::new(),
    }
}

#[cfg(feature = "databases")]
fn text_response(value: &str) -> ChatResponse {
    ChatResponse::new(ChatMessage::text("assistant", value))
}

#[cfg(feature = "databases")]
include!("privacy_tests/query_sharing.rs");

include!("privacy_tests/session_history.rs");

include!("privacy_tests/provider_gates.rs");

include!("privacy_tests/endpoint_policy.rs");
