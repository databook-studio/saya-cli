//! The row's meter and `/usage` read one session's usage: the token total, the
//! window share and the cost the row states are the ones the panel states, and
//! the `[ui] status_cost` switch takes the whole segment away.

use std::collections::BTreeMap;
use std::path::PathBuf;

use saya_agent::TokenUsage;
use saya_config::{ConnectionsFile, PriceOverrides, ResolutionInput, resolve};

use super::meters_of;
use crate::chat::{ops_usage::answer, window_tokens};
use crate::config::runtime::RuntimeConfig;
use crate::interactive::session::state::SessionState;
use crate::slash::UsageRequest;

fn runtime() -> RuntimeConfig {
    let connections = ConnectionsFile::default();
    let resolved = resolve(ResolutionInput::new(connections.clone())).expect("resolves");
    RuntimeConfig {
        resolved,
        connections,
        config_path: None,
        connections_path: None,
        cache_scope: PathBuf::from("/tmp/saya-meter-tests"),
        investigations_root: PathBuf::from("/tmp/saya-meter-tests/investigations"),
        secret_values: BTreeMap::new(),
    }
}

/// A scripted session on `model`: one answered request of 1M prompt and 100k
/// completion tokens whose last request sent 64k.
fn session(model: &str, reported_cost: Option<u64>) -> SessionState {
    let mut state = SessionState::new("s", None, model);
    state
        .usage
        .record(model, &TokenUsage::new(1_000_000, 100_000));
    state.usage.count_request();
    state.usage.note_request(Some(64_000), reported_cost);
    state
}

fn segment(state: &SessionState, runtime: &RuntimeConfig, show: bool) -> Option<String> {
    let window = window_tokens(runtime, &state.model);
    meters_of(state, window, &runtime.resolved.ai.prices, show).segment()
}

/// An estimated session: the row and the panel state the same token total,
/// share and tilde-marked cost.
#[test]
fn the_row_and_the_panel_state_the_same_estimate() {
    let runtime = runtime();
    let mut state = session("gpt-4o", None);

    let panel = answer(&mut state, &runtime, UsageRequest::show());
    let row = segment(&state, &runtime, true).expect("a segment");

    assert!(panel.contains("Prompt tokens: 1000000"), "{panel}");
    assert!(panel.contains("Completion tokens: 100000"), "{panel}");
    assert!(panel.contains("Context: 50% of 128000 tokens"), "{panel}");
    assert!(panel.contains("Cost: ~$3.5 "), "{panel}");
    assert_eq!(row, "1.1M tok · 50% ctx · ~$3.5");
}

/// A provider-reported cost is stated without a tilde by both.
#[test]
fn a_reported_cost_is_the_same_on_both_without_a_tilde() {
    let runtime = runtime();
    let mut state = session("gpt-4o", Some(31_200));

    let panel = answer(&mut state, &runtime, UsageRequest::show());
    let row = segment(&state, &runtime, true).expect("a segment");

    assert!(panel.contains("Cost: $0.0312"), "{panel}");
    assert_eq!(row, "1.1M tok · 50% ctx · $0.0312");
}

/// A model with no known price states no money at all, and no window no share.
#[test]
fn an_unknown_price_and_window_leave_only_the_tokens() {
    let runtime = runtime();
    let state = session("no-such-model", None);

    let row = segment(&state, &runtime, true).expect("a segment");

    assert_eq!(row, "1.1M tok");
}

/// A session that has not been answered has nothing to state.
#[test]
fn a_fresh_session_has_no_segment() {
    let runtime = runtime();
    let state = SessionState::new("s", None, "gpt-4o");

    assert_eq!(segment(&state, &runtime, true), None);
}

/// `[ui] status_cost = false` takes the whole segment away.
#[test]
fn the_switch_off_hides_the_segment() {
    let runtime = runtime();
    let state = session("gpt-4o", None);

    assert_eq!(segment(&state, &runtime, false), None);
    let _ = PriceOverrides::default();
}
