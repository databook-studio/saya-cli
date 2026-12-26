//! `/usage`: the session's one usage panel, and the spending limits it states
//! and sets.
//!
//! Both fronts answer through [`answer`], so the words, the window the context
//! share is measured against, and the limits it sets cannot differ
//! between them. Nothing here asks a provider: the figures are the session's own and
//! the spending record's, and the window is the configuration's.

use crate::config::runtime::RuntimeConfig;
use crate::interactive::session::state::SessionState;
use crate::setup::user_spending::{self, SpendingChange};
use crate::slash::{UsageLimit, UsageRequest};
use crate::spending::LimitKind;

/// The window of `model` in force: the configured override, otherwise the
/// built-in table's row for that model. One function, because `/usage`,
/// `/status` and the status row's meter divide the last request by the same
/// denominator — and the model is the session's, which `/model` moves, never
/// the launch-time model the runtime still names.
pub(crate) fn window_tokens(runtime: &RuntimeConfig, model: &str) -> Option<u64> {
    window_with_listing(runtime, model, &[])
}

/// The same, asking the provider's own listing, as far as it was already read,
/// for a model the built-in table does not know. A routing suffix such as
/// `:floor` is looked past; an unknown window stays unknown.
pub(crate) fn window_with_listing(
    runtime: &RuntimeConfig,
    model: &str,
    listed: &[super::pick::ListedModel],
) -> Option<u64> {
    let listing = |id: &str| {
        listed
            .iter()
            .find(|row| row.id == id)?
            .context_window_tokens
    };
    let base = saya_config::routed_base(model);
    runtime
        .resolved
        .ai
        .context_window_tokens
        .or_else(|| saya_config::context_window_tokens(model))
        .or_else(|| listing(model))
        .or_else(|| listing(base))
        .or_else(|| saya_config::context_window_tokens(base))
}

/// The panel after the request: what this session used, what the chat, the day
/// and the month cost, and the limits in force. An option sets its limit first;
/// one that could not be set is said above the panel.
pub(crate) fn answer(
    state: &mut SessionState,
    runtime: &RuntimeConfig,
    request: UsageRequest,
) -> String {
    let spending = &runtime.spending;
    let problem = request.change.and_then(|change| match change {
        UsageLimit::Chat(micros) => {
            spending.set_chat_limit(&state.id, micros);
            None
        }
        UsageLimit::Day(micros) => write_limit(LimitKind::Day, micros),
        UsageLimit::Month(micros) => write_limit(LimitKind::Month, micros),
    });
    let estimate = state.usage.estimated_cost(&runtime.resolved.prices);
    let session = state
        .usage
        .panel_with_estimate(window_tokens(runtime, &state.model), estimate.as_ref());
    let spent = spending.report(Some(&state.id));
    let spent = spent.map(|report| crate::spending::words::panel(&report));
    let parts = [problem, Some(session), spent];
    parts.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

/// Writes a limit into the user's own config, where every running session finds
/// it before its next request. The error in words, when it could not be.
fn write_limit(kind: LimitKind, micros: Option<u64>) -> Option<String> {
    let usd = micros.map(|micros| micros as f64 / 1_000_000.0);
    let home = crate::config::sources::user_config_dir();
    user_spending::write(&home, SpendingChange::Limit(kind, usd))
        .err()
        .map(|error| format!("The limit was not changed: {error}"))
}

#[cfg(test)]
#[path = "ops_usage_tests.rs"]
mod tests;
