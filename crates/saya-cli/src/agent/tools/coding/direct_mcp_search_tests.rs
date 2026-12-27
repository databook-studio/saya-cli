//! A root whose MCP family is past `[tools] mcp_search_threshold` advertises
//! `mcp_search` instead of the family; a tool the model found is advertised
//! from the next request on, and a call to one it has not found is refused
//! with the way to find it. At or below the threshold nothing changes.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::sync::Arc;

use saya_agent::{ApprovalDecider, ApprovalPolicy, CancellationToken, ToolError, ToolExecutor};
use serde_json::json;

use super::direct::RootTools;
use super::direct_tests::{working_checkout_root, working_checkout_root_with};
use crate::agent::tools::child::tests_root_compose_fixture as fixture;
use crate::mcp::client::McpTools;
use crate::mcp::client::support::{Fixture, TIMEOUTS, recording_operator};

/// The fixture server's three tools behind a lane whose threshold is
/// `threshold`, under `policy` with `operator`.
fn lane(
    label: &str,
    threshold: Option<usize>,
    policy: ApprovalPolicy,
    operator: Option<Arc<dyn crate::agent::tools::consent::Operator>>,
) -> Arc<McpTools> {
    let fixture = Fixture::new(label);
    let servers = fixture.servers_searching(&[], TIMEOUTS, threshold);
    McpTools::connect(
        &servers,
        std::sync::Arc::new(fixture.resolver(&[])),
        policy,
        operator,
        &crate::agent::tools::consent::Caller::Root {
            job_id: saya_types::JobId::parse("job-mcp-search").expect("a well-formed job id"),
        },
        CancellationToken::new(),
    )
    .expect("a configured server composes a lane")
}

async fn root(label: &str, threshold: Option<usize>) -> RootTools {
    let case = fixture::Fixture::new(label, &["tracked.txt"]).await;
    let mcp = lane(label, threshold, ApprovalPolicy::Bypass, None);
    let mut root = working_checkout_root_with(&case, None, Some(mcp)).await;
    if let RootTools::WorkingCheckout(direct) = &mut root {
        direct.attach_mcp_search();
    }
    root
}

fn names(root: &RootTools) -> Vec<String> {
    root.definitions().into_iter().map(|d| d.name).collect()
}

fn context() -> saya_agent::ToolExecutionContext {
    saya_agent::ToolExecutionContext {
        result_cap: 64 * 1024,
        cancellation: CancellationToken::new(),
    }
}

/// At the threshold (three tools, threshold three) and under the default, the
/// advertisement is the family exactly as before: same names, same order, no
/// `mcp_search`, and the same bytes as a root composed without the mechanism.
#[tokio::test]
async fn at_or_below_the_threshold_the_advertisement_is_unchanged() {
    let case = fixture::Fixture::new("mcp-search-below", &["tracked.txt"]).await;
    let plain = working_checkout_root_with(
        &case,
        None,
        Some(lane(
            "mcp-search-below-a",
            None,
            ApprovalPolicy::Bypass,
            None,
        )),
    )
    .await;
    let before = serde_json::to_string(&plain.definitions()).unwrap();
    for (label, threshold) in [
        ("mcp-search-below-b", Some(3)),
        ("mcp-search-below-c", None),
    ] {
        let root = root(label, threshold).await;
        let after = serde_json::to_string(&root.definitions()).unwrap();
        assert_eq!(before, after, "threshold {threshold:?} keeps today's bytes");
        assert!(!names(&root).contains(&"mcp_search".to_owned()));
        assert!(names(&root).contains(&"mcp__fixture__echo".to_owned()));
    }
}

/// Past the threshold only `mcp_search` stands for the family, and it is the
/// last name of the list.
#[tokio::test]
async fn above_the_threshold_only_the_search_tool_is_advertised() {
    let root = root("mcp-search-above", Some(2)).await;
    let names = names(&root);
    assert!(
        names.iter().all(|name| !name.starts_with("mcp__")),
        "{names:?}"
    );
    assert_eq!(
        names.last().map(String::as_str),
        Some("mcp_search"),
        "{names:?}"
    );
}

/// A search loads its matches: the next advertisement carries them, after
/// `mcp_search`, and the loaded tool is callable through the root.
#[tokio::test]
async fn a_found_tool_is_advertised_from_the_next_request_and_callable() {
    let root = root("mcp-search-load", Some(0)).await;
    let found = root
        .execute_with_context("mcp_search", json!({"query": "echo"}), context())
        .await
        .expect("the search answers");
    assert_eq!(found["matches"][0]["name"], "mcp__fixture__echo");
    let after = names(&root);
    assert_eq!(
        after[after.len() - 2..],
        ["mcp_search".to_owned(), "mcp__fixture__echo".to_owned()],
        "{after:?}"
    );
    assert!(!after.contains(&"mcp__fixture__secret".to_owned()));
    let called = root
        .execute_with_context("mcp__fixture__echo", json!({"text": "hi"}), context())
        .await
        .expect("a loaded tool is callable");
    assert!(called.to_string().contains("hi"), "{called}");
}

/// A call to a tool that was never found is refused in one line that points
/// at the search, through both entry points; it never reaches the server.
#[tokio::test]
async fn an_unloaded_call_is_refused_pointing_to_the_search() {
    let root = root("mcp-search-refuse", Some(0)).await;
    for outcome in [
        root.execute("mcp__fixture__echo", json!({"text": "hi"}))
            .await,
        root.execute_with_context("mcp__fixture__echo", json!({"text": "hi"}), context())
            .await,
    ] {
        let message = outcome.expect_err("not loaded").to_string();
        assert!(message.contains("mcp_search"), "{message}");
        assert!(!message.contains('\n'), "one line: {message}");
    }
    let unknown = root
        .execute("mcp__fixture__nothing", json!({}))
        .await
        .expect_err("not a tool at all");
    assert!(matches!(unknown, ToolError::UnsupportedTool), "{unknown:?}");
}

/// `[tools] allow` still takes tools away: the search never returns, and so
/// never loads, a tool the list removed, and the count against the threshold
/// is the allowed family.
#[tokio::test]
async fn the_search_covers_only_the_tools_the_list_allows() {
    let case = fixture::Fixture::new("mcp-search-allow", &["tracked.txt"]).await;
    let mcp = lane("mcp-search-allow", Some(0), ApprovalPolicy::Bypass, None);
    let mut root = working_checkout_root_with(&case, None, Some(mcp)).await;
    let RootTools::WorkingCheckout(direct) = &mut root else {
        panic!("a working checkout");
    };
    let allow = saya_config::ResolvedTools::from_stated(Some(&[
        "read".to_owned(),
        "mcp__fixture__echo".to_owned(),
    ]))
    .unwrap();
    crate::agent::tools::narrow(&mut direct.defs, &allow);
    direct.attach_mcp_search();
    let secret = root
        .execute("mcp_search", json!({"query": "secret token"}))
        .await
        .unwrap();
    assert!(secret["matches"].as_array().unwrap().is_empty(), "{secret}");
    assert!(!names(&root).contains(&"mcp__fixture__secret".to_owned()));
}

/// Consent is unchanged for a loaded tool: under `ask` the operator is asked
/// once per call, and `mcp_search` itself asks nobody.
#[tokio::test]
async fn approvals_are_unchanged_for_a_loaded_tool() {
    let operator = recording_operator(true);
    let case = fixture::Fixture::new("mcp-search-approve", &["tracked.txt"]).await;
    let mcp = lane(
        "mcp-search-approve",
        Some(0),
        ApprovalPolicy::Ask,
        Some(Arc::clone(&operator) as Arc<dyn crate::agent::tools::consent::Operator>),
    );
    let mut root = working_checkout_root_with(&case, None, Some(mcp)).await;
    if let RootTools::WorkingCheckout(direct) = &mut root {
        direct.attach_mcp_search();
    }
    let search = root.definitions().pop().expect("the search tool");
    assert_eq!(search.name, "mcp_search");
    assert!(root.approve(&search, &json!({"query": "echo"})).await);
    assert!(operator.subjects().is_empty(), "the search asks nobody");
    root.execute("mcp_search", json!({"query": "echo"}))
        .await
        .unwrap();
    let echo = root.definitions().pop().expect("the loaded tool");
    assert_eq!(echo.name, "mcp__fixture__echo");
    assert!(root.approve(&echo, &json!({"text": "hi"})).await);
    assert_eq!(
        operator.subjects().len(),
        1,
        "the loaded tool is asked about"
    );
}

/// A root with no MCP lane never advertises the search.
#[tokio::test]
async fn a_root_without_servers_has_no_search_tool() {
    let case = fixture::Fixture::new("mcp-search-none", &["tracked.txt"]).await;
    let mut root = working_checkout_root(&case).await;
    if let RootTools::WorkingCheckout(direct) = &mut root {
        direct.attach_mcp_search();
    }
    assert!(!names(&root).contains(&"mcp_search".to_owned()));
}

/// A server the host switched off for the session is not discoverable: the
/// search returns none of its tools and loads none, and switching it back on
/// makes it found again.
#[tokio::test]
async fn a_switched_off_server_is_not_found_by_the_search() {
    let case = fixture::Fixture::new("mcp-search-off", &["tracked.txt"]).await;
    let mcp = lane("mcp-search-off", Some(0), ApprovalPolicy::Bypass, None);
    let mut root = working_checkout_root_with(&case, None, Some(Arc::clone(&mcp))).await;
    if let RootTools::WorkingCheckout(direct) = &mut root {
        direct.attach_mcp_search();
    }
    assert!(mcp.set_enabled("fixture", false));
    let found = root
        .execute("mcp_search", json!({"query": "echo"}))
        .await
        .unwrap();
    assert!(found["matches"].as_array().unwrap().is_empty(), "{found}");
    assert!(!names(&root).contains(&"mcp__fixture__echo".to_owned()));
    assert!(mcp.set_enabled("fixture", true));
    let found = root
        .execute("mcp_search", json!({"query": "echo"}))
        .await
        .unwrap();
    assert_eq!(found["matches"][0]["name"], "mcp__fixture__echo", "{found}");
}
