//! What a request carries once a slow MCP server has joined a running root.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::sync::Arc;
use std::time::Duration;

use saya_agent::{ApprovalPolicy, ToolDefinition};

use super::direct::RootTools;
use super::direct_tests::{working_checkout_root, working_checkout_root_with};
use crate::agent::tools::child::tests_root_compose_fixture::Fixture as Case;
use crate::mcp::client::McpTools;
use crate::mcp::client::roster_tests::settled;
use crate::mcp::client::support::{Fixture, lane};

/// A root over a server that is there and one that is not yet.
async fn root(label: &str, threshold: Option<usize>) -> (RootTools, Arc<McpTools>, Case) {
    let case = Case::new(label, &["tracked.txt"]).await;
    let fixture = Fixture::new(label);
    let wait = Duration::from_millis(50);
    let servers = [("a", 1500), ("quick", 0)];
    let (servers, resolver) = fixture.slow_servers(&servers, wait, threshold);
    let mcp = lane(&servers, &resolver, ApprovalPolicy::Bypass, None).expect("a lane");
    let mut root = working_checkout_root_with(&case, None, Some(Arc::clone(&mcp))).await;
    if let RootTools::WorkingCheckout(direct) = &mut root {
        direct.attach_mcp_search();
    }
    (root, mcp, case)
}

fn added(before: &[ToolDefinition], after: &[ToolDefinition]) -> Vec<String> {
    let bytes = |tools: &[ToolDefinition]| serde_json::to_string(tools).unwrap();
    assert_eq!(bytes(before), bytes(&after[..before.len()]), "the prefix");
    let rest = after[before.len()..].iter();
    rest.map(|tool| tool.name.clone()).collect()
}

#[tokio::test]
async fn a_late_servers_tools_are_appended_at_the_turn_that_takes_them_in() {
    let (root, mcp, _case) = root("mcp-late", None).await;
    let before = root.definitions();
    settled(&mcp);
    assert!(added(&before, &root.definitions()).is_empty(), "mid-turn");
    root.join_late_mcp();
    let after = root.definitions();
    assert_eq!(
        added(&before, &after),
        ["mcp__a__echo", "mcp__a__fail", "mcp__a__secret"]
    );
    root.join_late_mcp();
    assert!(added(&after, &root.definitions()).is_empty());
}

#[tokio::test]
async fn late_tools_past_the_threshold_are_found_by_the_search() {
    let (root, mcp, _case) = root("mcp-late-search", Some(4)).await;
    let before = root.definitions();
    settled(&mcp);
    root.join_late_mcp();
    let after = root.definitions();
    assert_eq!(added(&before, &after), ["mcp_search"]);
    let RootTools::WorkingCheckout(direct) = &root else {
        panic!("a write job composes a working checkout");
    };
    let query = serde_json::json!({"query": "mcp__a__echo"});
    direct.mcp_search.get().unwrap().search(&query).unwrap();
    assert!(added(&after, &root.definitions()).contains(&"mcp__a__echo".to_owned()));
    assert!(direct.advertises("mcp__quick__echo"), "what was sent stays");
}

#[tokio::test]
async fn a_root_without_servers_sends_what_it_always_did() {
    let case = Case::new("mcp-late-none", &["tracked.txt"]).await;
    let root = working_checkout_root(&case).await;
    let before = root.definitions();
    root.join_late_mcp();
    assert!(added(&before, &root.definitions()).is_empty());
}
