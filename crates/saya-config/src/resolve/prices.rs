//! `[ai] price_*_per_mtok`: the user's own prices, in US dollars per million
//! tokens, resolved to the integer micro-USD the cost arithmetic uses.

use std::collections::BTreeMap;

use crate::{ConfigError, ModelPriceFile, PriceBook, PriceOverrides, model::AiFile};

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

/// The model `[ai] price_*` was stated for.
pub(super) enum PricedModel {
    /// The one the trusted layers name, or the one that runs when they name none.
    Stated(Option<String>),
    /// Only a project named one, which the user's price says nothing about.
    Unknown,
}

impl PricedModel {
    pub(super) fn or_running(self, running: &str) -> Option<String> {
        match self {
            Self::Stated(model) => Some(model.unwrap_or_else(|| running.to_owned())),
            Self::Unknown => None,
        }
    }
}

/// Every price the user stated, bound to its model: `stated` to `model`, the one
/// the `[ai]` price was stated beside (`None` when it was stated beside none),
/// and the `named` ones of `spending.toml`.
pub(super) fn book(
    stated: PriceOverrides,
    model: Option<String>,
    named: &BTreeMap<String, PriceOverrides>,
) -> PriceBook {
    PriceBook {
        stated: model
            .filter(|_| stated != PriceOverrides::default())
            .map(|model| (model, stated)),
        named: named.clone(),
    }
}

/// One named model's prices.
pub(crate) fn price_overrides(price: &ModelPriceFile) -> Result<PriceOverrides, ConfigError> {
    Ok(PriceOverrides {
        input_micros_per_mtok: micros("prices.input_per_mtok", price.input_per_mtok)?,
        output_micros_per_mtok: micros("prices.output_per_mtok", price.output_per_mtok)?,
        cached_input_micros_per_mtok: micros(
            "prices.cached_input_per_mtok",
            price.cached_input_per_mtok,
        )?,
    })
}
