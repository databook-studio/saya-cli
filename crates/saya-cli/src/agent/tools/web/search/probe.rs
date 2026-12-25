//! One fixed query of the configured backend, for a host's "test" button. The
//! press is the consent; the request, its bounds and its egress are the tool's
//! own.

use saya_agent::{ApprovalPolicy, CancellationToken};
use serde_json::{Value, json};

use super::{WebSearchTool, limits};
use crate::agent::tools::web::WebEgress;

/// What is asked. It says nothing about the user or their work.
const QUERY: &str = "saya web search test";

/// How many results came back, or why none could.
pub(crate) async fn probe(egress: &WebEgress, stop: CancellationToken) -> Result<u64, String> {
    let Some(configured) = egress.search() else {
        return Err("no search service is configured".to_owned());
    };
    let tool = WebSearchTool::new(
        egress.client(limits()),
        configured.backend.clone(),
        std::sync::Arc::clone(&configured.resolver),
        ApprovalPolicy::Bypass,
        None,
        stop,
    );
    let answer = tool
        .call("web_search", &json!({"query": QUERY, "max_results": 3}))
        .await
        .map_err(|error| error.to_string())?;
    Ok(answer.get("results").and_then(Value::as_u64).unwrap_or(0))
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
