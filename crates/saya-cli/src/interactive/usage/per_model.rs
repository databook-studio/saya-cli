//! The answering tokens a session spent, kept per model.
//!
//! A cost estimate prices tokens at the model that spent them, so a session
//! that switched model keeps each stretch at its own price. The map is
//! bounded: a session that touches more than [`MAX_MODELS`] models states no
//! estimate rather than one priced wrongly.

use std::collections::BTreeMap;

use saya_agent::TokenUsage;
use saya_config::{CostBasis, CostUsage, Estimate, PriceOverrides};

/// Distinct models a session's estimate is kept for.
pub(crate) const MAX_MODELS: usize = 16;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ModelTokens {
    input: u64,
    output: u64,
    cached: u64,
    reported_cached: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PerModel {
    models: BTreeMap<String, ModelTokens>,
    /// A model beyond the cap spent tokens that are not kept: the estimate is
    /// unknown from then on.
    overflowed: bool,
}

impl PerModel {
    /// Adds one call's tokens to `model`'s total. A call of no tokens adds
    /// nothing, so it cannot take up a place in the map.
    pub(crate) fn add(&mut self, model: &str, usage: &TokenUsage) {
        if usage.input_tokens == 0 && usage.output_tokens == 0 {
            return;
        }
        if !self.models.contains_key(model) && self.models.len() >= MAX_MODELS {
            self.overflowed = true;
            return;
        }
        let tokens = self.models.entry(model.to_owned()).or_default();
        tokens.input = tokens.input.saturating_add(usage.input_tokens);
        tokens.output = tokens.output.saturating_add(usage.output_tokens);
        if let Some(cached) = usage.cached_input_tokens {
            tokens.cached = tokens.cached.saturating_add(cached);
            tokens.reported_cached = true;
        }
    }

    /// The sum of each model's own estimate. `None` when nothing was spent,
    /// the cap was exceeded, or any model's price is unknown — an unknown
    /// price is never a zero, and one model's is not borrowed from another.
    pub(crate) fn estimate(&self, prices: &PriceOverrides) -> Option<Estimate> {
        if self.overflowed || self.models.is_empty() {
            return None;
        }
        let mut micros = 0u64;
        let mut read_on: Option<&'static str> = None;
        let mut configured = false;
        for (model, tokens) in &self.models {
            let usage = CostUsage {
                input_tokens: tokens.input,
                output_tokens: tokens.output,
                cached_input_tokens: tokens.reported_cached.then_some(tokens.cached),
                reported_cost_micros: None,
            };
            let one = saya_config::cost(model, &usage, prices)?;
            micros = micros.saturating_add(one.micros);
            match one.basis {
                // The oldest list date is the one the sum can be trusted to.
                CostBasis::ListPrice { read_on: date } => {
                    read_on = Some(read_on.map_or(date, |seen| seen.min(date)));
                }
                CostBasis::Configured | CostBasis::Reported => configured = true,
            }
        }
        let basis = match read_on {
            Some(read_on) if !configured => CostBasis::ListPrice { read_on },
            _ => CostBasis::Configured,
        };
        Some(Estimate { micros, basis })
    }
}
