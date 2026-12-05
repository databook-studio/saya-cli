//! `[ai] price_*_per_mtok`: the user's own prices, in US dollars per million
//! tokens, resolved to the integer micro-USD the cost arithmetic uses.

use crate::{ConfigError, PriceOverrides, model::AiFile};

/// One declared price in micro-USD, or a refusal. Zero is allowed — a local
/// gateway is genuinely free — but a negative or non-finite price is a typo.
fn micros(field: &'static str, dollars: Option<f64>) -> Result<Option<u64>, ConfigError> {
    let Some(value) = dollars else {
        return Ok(None);
    };
    if !value.is_finite() || value < 0.0 {
        return Err(ConfigError::InvalidPrice { field });
    }
    // Saturating float-to-int cast: an absurd price clamps rather than wraps.
    Ok(Some((value * 1_000_000.0).round() as u64))
}

pub(super) fn resolve_prices(ai: &AiFile) -> Result<PriceOverrides, ConfigError> {
    Ok(PriceOverrides {
        input_micros_per_mtok: micros("price_input_per_mtok", ai.price_input_per_mtok)?,
        output_micros_per_mtok: micros("price_output_per_mtok", ai.price_output_per_mtok)?,
        cached_input_micros_per_mtok: micros(
            "price_cached_input_per_mtok",
            ai.price_cached_input_per_mtok,
        )?,
    })
}
