//! `/usage`'s denominator is the window of the model the session is on, never
//! the launch-time model the runtime was composed with. A configured override
//! still wins over the table.

use std::collections::BTreeMap;
use std::path::PathBuf;

use saya_config::{ConnectionsFile, ResolutionInput, resolve};

use super::answer;
use crate::config::runtime::RuntimeConfig;
use crate::interactive::session::state::SessionState;
use crate::slash::UsageRequest;

/// A runtime whose launch-time model is `model`, with the stated override.
fn runtime_for(model: &str, window: Option<u64>) -> RuntimeConfig {
    let connections = ConnectionsFile::default();
    let mut resolved = resolve(ResolutionInput::new(connections.clone())).expect("resolves");
    resolved.ai.model = model.to_owned();
    resolved.ai.context_window_tokens = window;
    RuntimeConfig {
        resolved,
        connections,
        config_path: None,
        connections_path: None,
        cache_scope: PathBuf::from("/tmp/saya-ops-usage-tests"),
        investigations_root: PathBuf::from("/tmp/saya-ops-usage-tests/investigations"),
        secret_values: BTreeMap::new(),
        spending: Default::default(),
    }
}

/// The share is measured against the session's model, not the one the launch
/// resolved: `/model` moved the former and left the latter naming the old one.
#[test]
fn the_context_share_uses_the_session_model_not_the_launch_model() {
    let runtime = runtime_for("claude-sonnet-5", None);
    let mut state = SessionState::new("s", None, "gpt-4o");
    state.usage.note_request(Some(64_000), None);

    let panel = answer(&mut state, &runtime, UsageRequest::show());

    assert!(
        panel.contains("Context: 50% of 128000 tokens"),
        "the session model's window is the denominator:\n{panel}"
    );
}

/// A configured window is a fact about the deployment, so it still overrides
/// the table row for whichever model the session is on.
#[test]
fn a_configured_window_still_overrides_the_table_row() {
    let runtime = runtime_for("claude-sonnet-5", Some(64_000));
    let mut state = SessionState::new("s", None, "gpt-4o");
    state.usage.note_request(Some(32_000), None);

    let panel = answer(&mut state, &runtime, UsageRequest::show());

    assert!(
        panel.contains("Context: 50% of 64000 tokens"),
        "the stated window is the denominator:\n{panel}"
    );
}

/// With no provider-reported cost, the panel states an estimate from the
/// catalogue's list price and says so: the figure is never mistaken for a bill.
#[test]
fn an_unreported_cost_is_estimated_from_the_list_price_and_labelled() {
    let runtime = runtime_for("gpt-4o", None);
    let mut state = SessionState::new("s", None, "gpt-4o");
    state
        .usage
        .record("gpt-4o", &saya_agent::TokenUsage::new(1_000_000, 100_000));
    state.usage.count_request();

    let panel = answer(&mut state, &runtime, UsageRequest::show());

    assert!(
        panel.contains("Cost: ~$3.5 — estimated (list price, 2026-12-05)"),
        "{panel}"
    );
}

/// A model with no known price stays "not reported": no estimate, no zero.
#[test]
fn an_unpriced_model_gets_no_estimate() {
    let runtime = runtime_for("gateway-only-model", None);
    let mut state = SessionState::new("s", None, "gateway-only-model");
    state.usage.record(
        "gateway-only-model",
        &saya_agent::TokenUsage::new(1_000_000, 100_000),
    );

    let panel = answer(&mut state, &runtime, UsageRequest::show());

    assert!(
        panel.contains("Cost: not reported by the provider"),
        "{panel}"
    );
}

/// A configured price prices a gateway model and the label says it is the
/// user's own.
#[test]
fn a_configured_price_is_labelled_as_configured() {
    let mut runtime = runtime_for("gateway-only-model", None);
    runtime.resolved.prices = crate::spending::test_support::resolved(
        "[ai.prices.gateway-only-model]\ninput_per_mtok = 1\noutput_per_mtok = 2\n",
    )
    .prices;
    let mut state = SessionState::new("s", None, "gateway-only-model");
    state.usage.record(
        "gateway-only-model",
        &saya_agent::TokenUsage::new(1_000_000, 500_000),
    );

    let panel = answer(&mut state, &runtime, UsageRequest::show());

    assert!(
        panel.contains("Cost: ~$2 — estimated (configured price)"),
        "{panel}"
    );
}

/// A cost the provider reported is shown as reported, never replaced.
#[test]
fn a_reported_cost_is_never_replaced_by_an_estimate() {
    let runtime = runtime_for("gpt-4o", None);
    let mut state = SessionState::new("s", None, "gpt-4o");
    state
        .usage
        .record("gpt-4o", &saya_agent::TokenUsage::new(1_000_000, 100_000));
    state.usage.note_request(Some(1_000_000), Some(1_500_000));

    let panel = answer(&mut state, &runtime, UsageRequest::show());

    assert!(panel.contains("Cost: $1.5\n"), "{panel}");
}
