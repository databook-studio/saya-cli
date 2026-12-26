//! A run's end stops its MCP servers itself, whoever still holds them: a
//! surface that reads a session's servers must not keep them running.

#![cfg(unix)]

use std::sync::Arc;
use std::time::Duration;

use saya_agent::{ApprovalPolicy, NoopEventSink};

use super::TurnInputs;
use super::parent_turn_fixture::in_place_writing as in_place;
use super::parent_turn_provider::{Reply, Scripted};
use crate::mcp::client::support::{Fixture, lane};
use crate::mcp::client::{McpTools, ServerState};

fn states(servers: &McpTools) -> Vec<ServerState> {
    servers.status().into_iter().map(|row| row.state).collect()
}

/// One server that is starting for a minute and one that is connected.
fn servers(label: &str) -> Arc<McpTools> {
    let slow = [("a", 60_000), ("quick", 0)];
    let (servers, resolver) =
        Fixture::new(label).slow_servers(&slow, Duration::from_millis(50), None);
    let held = lane(&servers, &resolver, ApprovalPolicy::Bypass, None).expect("a lane");
    assert_eq!(
        states(&held),
        [ServerState::Starting, ServerState::Connected]
    );
    held
}

#[tokio::test]
async fn a_quit_has_stopped_the_servers_when_it_returns() {
    let provider = Scripted::start_with_script(vec![]);
    let fixture = in_place("end-servers-quit", &provider.endpoint).await;
    let held = servers("end servers quit");
    fixture.job.handles().note_mcp(Some(&held));
    fixture.job.run_quit().await;
    assert_eq!(states(&held), [ServerState::Failed; 2]);
}

#[tokio::test]
async fn a_finished_run_has_stopped_the_servers_when_it_returns() {
    let provider = Scripted::start_with_script(vec![Reply::Text("done")]);
    let fixture = in_place("end-servers-finish", &provider.endpoint).await;
    let turn = fixture.job.run_open(&NoopEventSink, TurnInputs::default());
    turn.await.expect("the turn runs");
    let held = servers("end servers finish");
    fixture.job.handles().note_mcp(Some(&held));
    fixture.job.run_finish(None).await.expect("the run ends");
    assert_eq!(states(&held), [ServerState::Failed; 2]);
}
