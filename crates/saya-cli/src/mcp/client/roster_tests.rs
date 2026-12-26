//! Servers that are slow to start: what the first message waits for, how a late
//! one joins, and that nothing goes on starting for a lane that has ended.

use std::sync::Arc;
use std::time::{Duration, Instant};

use saya_agent::{ApprovalPolicy, CancellationToken};

use super::support::{Fixture, lane, lane_with_cancellation};
use super::{McpTools, ServerState};

const SHORT: Duration = Duration::from_millis(50);

fn names(lane: &McpTools) -> Vec<String> {
    lane.definitions().into_iter().map(|d| d.name).collect()
}

fn states(lane: &McpTools) -> Vec<ServerState> {
    lane.status().into_iter().map(|row| row.state).collect()
}

/// Waits until no server of `lane` is starting any more.
pub(crate) fn settled(lane: &McpTools) {
    let until = Instant::now() + Duration::from_secs(20);
    while states(lane).contains(&ServerState::Starting) {
        assert!(Instant::now() < until, "still starting");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn started(servers: &[(&str, u64)], first_wait: Duration) -> Arc<McpTools> {
    let fixture = Fixture::new("slow servers");
    let (servers, resolver) = fixture.slow_servers(servers, first_wait, None);
    lane(&servers, &resolver, ApprovalPolicy::Bypass, None).expect("a lane")
}

#[test]
fn slow_servers_hold_up_nobody_and_join_behind_the_others_in_order() {
    let lane = started(&[("a", 2500), ("b", 1500), ("quick", 0)], SHORT);
    use ServerState::{Connected, Starting};
    assert_eq!(states(&lane), [Starting, Starting, Connected]);
    let before = names(&lane);
    assert_eq!(before.len(), 3);
    assert!(before.iter().all(|name| name.starts_with("mcp__quick__")));

    settled(&lane);
    // Ready is not joined: the list changes only when a turn takes them in.
    assert_eq!(states(&lane), [Connected; 3]);
    assert_eq!(names(&lane), before);

    let joined: Vec<String> = lane.join().into_iter().map(|d| d.name).collect();
    assert_eq!(joined.len(), 6);
    assert!(joined[..3].iter().all(|name| name.starts_with("mcp__a__")));
    assert!(joined[3..].iter().all(|name| name.starts_with("mcp__b__")));
    assert_eq!(names(&lane), [before, joined].concat());
    assert!(lane.join().is_empty(), "a server joins once");
}

#[test]
fn a_server_is_said_to_be_starting_and_then_to_be_ready_once_each() {
    let lane = started(&[("a", 1500), ("quick", 0)], SHORT);
    let first = lane.notices();
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(first[0].contains("\"a\" is still starting"), "{first:?}");
    assert!(lane.notices().is_empty());
    settled(&lane);
    assert_eq!(lane.notices(), ["MCP server \"a\" is ready: 3 tools."]);
    assert!(lane.notices().is_empty());
}

#[test]
fn a_server_that_ran_out_of_time_is_said_with_what_to_do() {
    let fixture = Fixture::new("slow hang");
    let vars = [("FIXTURE_MODE", "hang")];
    let servers = fixture.servers(&vars, (300, 300));
    let lane = lane(
        &servers,
        &fixture.resolver(&vars),
        ApprovalPolicy::Bypass,
        None,
    )
    .expect("a lane");
    assert!(lane.status()[0].timed_out);
    assert_eq!(
        lane.notices(),
        [
            "MCP server \"fixture\" did not start: the server did not answer within 300 ms; its \
          first start may take longer. Test it with `saya mcp test fixture`."
        ]
    );
}

#[test]
fn a_surface_that_cannot_take_a_server_in_later_stops_it() {
    let lane = started(&[("a", 60_000), ("quick", 0)], SHORT);
    lane.give_up_starting();
    use ServerState::{Connected, Failed};
    assert_eq!(states(&lane), [Failed, Connected]);
    assert!(lane.join().is_empty());
    assert_eq!(names(&lane).len(), 3);
}

#[test]
fn a_cancelled_run_waits_for_nobody() {
    let fixture = Fixture::new("slow cancelled");
    let wait = Duration::from_secs(60);
    let (servers, resolver) = fixture.slow_servers(&[("a", 60_000)], wait, None);
    let cancellation = CancellationToken::new();
    let cancel = cancellation.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        cancel.cancel();
    });
    let begun = Instant::now();
    let policy = ApprovalPolicy::Bypass;
    let lane = lane_with_cancellation(&servers, &resolver, policy, None, cancellation);
    drop(lane);
    assert!(begun.elapsed() < Duration::from_secs(20));
}
