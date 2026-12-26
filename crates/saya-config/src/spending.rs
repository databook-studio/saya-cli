//! `spending.toml`: the person's day and month limits, and their own price for
//! a model they name.
//!
//! A file of its own in the user's configuration folder: an older SAYA refuses
//! a `config.toml` with a key it does not know, and two versions may share a
//! folder. No other layer states these settings, so no project file can. A key
//! this version does not know is reported and not refused, so that a later one
//! can add some.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::limits::cost_micros;
use crate::resolve::price_overrides;
use crate::{ConfigError, PriceOverrides};

/// The file's name.
pub const SPENDING_FILE: &str = "spending.toml";

/// What the file states, checked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpendingSettings {
    /// What one local calendar day may cost, in micro-USD; `None` is no limit.
    pub day_cost_micros: Option<u64>,
    /// The same for one local calendar month.
    pub month_cost_micros: Option<u64>,
    /// The person's own prices, by model, on whatever endpoint.
    pub prices: BTreeMap<String, PriceOverrides>,
    /// Dotted keys this version does not know; nothing follows them.
    pub unknown: Vec<String>,
}

/// One model's own prices, in US dollars per million tokens. A price left out
/// falls back to the bundled list price of that model, when there is one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
pub struct ModelPriceFile {
    pub input_per_mtok: Option<f64>,
    pub output_per_mtok: Option<f64>,
    pub cached_input_per_mtok: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct File {
    limits: Limits,
    ai: Ai,
    #[serde(flatten)]
    other: Other,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Limits {
    day_cost_usd: Option<toml::Value>,
    month_cost_usd: Option<toml::Value>,
    #[serde(flatten)]
    other: Other,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Ai {
    prices: BTreeMap<String, Price>,
    #[serde(flatten)]
    other: Other,
}

#[derive(Debug, Deserialize)]
struct Price {
    #[serde(flatten)]
    stated: ModelPriceFile,
    #[serde(flatten)]
    other: Other,
}

type Other = BTreeMap<String, toml::Value>;

impl SpendingSettings {
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let file: File = toml::from_str(text)
            .map_err(|error| ConfigError::Parse(crate::model::safe_parse_message(text, &error)))?;
        let mut unknown: Vec<String> = file.other.into_keys().collect();
        unknown.extend(file.limits.other.keys().map(|key| format!("limits.{key}")));
        unknown.extend(file.ai.other.keys().map(|key| format!("ai.{key}")));
        let mut prices = BTreeMap::new();
        for (model, price) in file.ai.prices {
            let known = ["input_per_mtok", "output_per_mtok", "cached_input_per_mtok"];
            let more = price
                .other
                .keys()
                .filter(|key| !known.contains(&key.as_str()));
            unknown.extend(more.map(|key| format!("ai.prices.{model}.{key}")));
            prices.insert(model, price_overrides(&price.stated)?);
        }
        let limits = &file.limits;
        let amount = |stated: Option<&toml::Value>, key| {
            cost_micros(stated, key).map_err(|_| ConfigError::InvalidCost { key })
        };
        Ok(Self {
            day_cost_micros: amount(limits.day_cost_usd.as_ref(), "limits.day_cost_usd")?,
            month_cost_micros: amount(limits.month_cost_usd.as_ref(), "limits.month_cost_usd")?,
            prices,
            unknown,
        })
    }
}
