//! What one finished call cost, and what that figure rests on.

use saya_agent::TokenUsage;
use saya_config::{CostBasis, CostUsage, PriceBook, ResolvedAi};
use saya_store::SpendingBasis;

/// The most one call can credibly cost, in micro-USD (10,000 US dollars), and
/// use in tokens. A figure beyond either is a mistake of the provider's, and
/// one mistake must not use up a month.
const CREDIBLE_MICROS: u64 = 10_000_000_000;
const CREDIBLE_TOKENS: u64 = 1_000_000_000;

/// The endpoint a provider talks to, as far as a price depends on it.
#[derive(Debug, Clone)]
pub(super) struct Endpoint {
    /// The provider or preset name; never an address.
    pub(super) provider: String,
    /// Answered on this computer.
    local: bool,
}

impl Endpoint {
    pub(super) fn of(ai: &ResolvedAi) -> Self {
        Self {
            provider: ai.preset.unwrap_or(ai.provider.as_str()).to_owned(),
            local: crate::agent::turn_config::is_local_endpoint(
                ai.provider,
                ai.base_url.as_deref(),
            ),
        }
    }

    /// Whether `model` runs here and so costs nothing. A local runtime also
    /// passes some models on to its vendor, which it marks in their tag.
    pub(super) fn is_free(&self, model: &str) -> bool {
        let passed_on = model.rsplit_once(':').is_some_and(|(_, tag)| {
            tag.eq_ignore_ascii_case("cloud") || tag.to_ascii_lowercase().ends_with("-cloud")
        });
        self.local && !passed_on
    }
}

/// One call's figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Priced {
    pub(super) basis: SpendingBasis,
    pub(super) micros: u64,
    pub(super) input_tokens: u64,
    pub(super) output_tokens: u64,
}

/// The provider's own figure first, else an estimate from a known price, else
/// unknown.
pub(super) fn priced(
    usage: Option<&TokenUsage>,
    model: &str,
    endpoint: &Endpoint,
    (prices, on_ai_route): (&PriceBook, bool),
) -> Priced {
    let usage = usage.copied().unwrap_or_default();
    let credible = usage.input_tokens <= CREDIBLE_TOKENS && usage.output_tokens <= CREDIBLE_TOKENS;
    let (input_tokens, output_tokens) = match credible {
        true => (usage.input_tokens, usage.output_tokens),
        false => (0, 0),
    };
    let with = |basis, micros| Priced {
        basis,
        micros,
        input_tokens,
        output_tokens,
    };
    if let Some(micros) = usage.cost_micros.filter(|cost| *cost <= CREDIBLE_MICROS) {
        return with(SpendingBasis::Reported, micros);
    }
    if endpoint.is_free(model) {
        return with(SpendingBasis::Local, 0);
    }
    // Every request has input: no tokens at all is a provider that said
    // nothing, not a call that cost nothing.
    if input_tokens == 0 && output_tokens == 0 {
        return with(SpendingBasis::Unknown, 0);
    }
    let counted = CostUsage {
        input_tokens,
        output_tokens,
        cached_input_tokens: usage.cached_input_tokens,
        reported_cost_micros: None,
    };
    match prices.cost(model, &counted, on_ai_route) {
        Some(estimate) => with(
            match estimate.basis {
                CostBasis::ListPrice { .. } => SpendingBasis::ListPrice,
                CostBasis::Configured | CostBasis::Reported => SpendingBasis::OwnPrice,
            },
            estimate.micros,
        ),
        None => with(SpendingBasis::Unknown, 0),
    }
}

#[cfg(test)]
#[path = "price_tests.rs"]
mod tests;
