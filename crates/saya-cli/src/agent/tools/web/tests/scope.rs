//! A job's stated fetch destinations: the statement is the approval for the
//! hosts it names — no operator is needed under `ask` — and every other host
//! is refused before anything connects.

use std::sync::Arc;

use saya_agent::{ApprovalDecider, ApprovalPolicy, CancellationToken, ToolError};
use saya_harness::fetch::FetchDestination;

use super::super::definition::definition;
use super::super::fixture::{CannedNet, HOST, call, job, url};
use super::super::{WebEgress, WebTools};
use crate::agent::tools::consent::Caller;

fn lane(net: Arc<CannedNet>, scope: &[(&str, &str)], policy: ApprovalPolicy) -> WebTools {
    let destinations = scope
        .iter()
        .map(|(scheme, host)| FetchDestination::new(scheme, host))
        .collect();
    let egress = WebEgress::new(net, None).with_fetch_scope(destinations);
    WebTools::compose(
        &egress,
        policy,
        None,
        &Caller::Root { job_id: job() },
        CancellationToken::new(),
    )
    .expect("ask advertises the lane")
}

#[tokio::test]
async fn a_stated_host_is_fetched_under_ask_with_no_operator() {
    let net = Arc::new(CannedNet::serving("hello"));
    let tools = lane(Arc::clone(&net), &[("https", HOST)], ApprovalPolicy::Ask);
    assert!(tools.approve(&definition(), &call(&url("/a"))).await);
    assert_eq!(
        tools.would_ask(&definition(), &call(&url("/a"))),
        Some(false)
    );
    let fetched = tools.call("web_fetch", &call(&url("/a"))).await;
    assert_eq!(fetched.expect("the stated host is served")["status"], 200);
}

#[tokio::test]
async fn any_other_host_is_refused_before_it_connects() {
    let net = Arc::new(CannedNet::serving("hello"));
    let tools = lane(
        Arc::clone(&net),
        &[("https", "elsewhere.example.org")],
        ApprovalPolicy::Ask,
    );
    let outcome = tools.call("web_fetch", &call(&url("/a"))).await;
    assert!(
        matches!(&outcome, Err(ToolError::Fetch(detail)) if detail.contains("not a destination")),
        "an unstated host is refused: {outcome:?}"
    );
    assert_eq!(net.requests(), 0, "nothing connected");
}

#[tokio::test]
async fn a_redirect_off_the_stated_hosts_is_refused() {
    let net = Arc::new(CannedNet::serving("hello").redirecting());
    let tools = lane(Arc::clone(&net), &[("https", HOST)], ApprovalPolicy::Ask);
    let outcome = tools.call("web_fetch", &call(&url("/a"))).await;
    assert!(
        matches!(&outcome, Err(ToolError::Fetch(_))),
        "the hop to another host is judged too: {outcome:?}"
    );
}

#[tokio::test]
async fn without_a_stated_scope_ask_still_needs_an_operator() {
    let net = Arc::new(CannedNet::serving("hello"));
    let egress = WebEgress::new(net, None);
    let tools = WebTools::compose(
        &egress,
        ApprovalPolicy::Ask,
        None,
        &Caller::Root { job_id: job() },
        CancellationToken::new(),
    )
    .expect("ask advertises the lane");
    assert!(!tools.approve(&definition(), &call(&url("/a"))).await);
}
