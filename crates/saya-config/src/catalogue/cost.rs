//! Cost: a pure function from a model and its usage to money, labelled by where
//! the figure came from.

/// User-declared prices, micro-USD per million tokens. Each present field wins
/// over the catalogue's list price.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PriceOverrides {
    pub input_micros_per_mtok: Option<u64>,
    pub output_micros_per_mtok: Option<u64>,
    pub cached_input_micros_per_mtok: Option<u64>,
}

/// The usage a cost is computed from. `cached_input_tokens` is a subset of
/// `input_tokens`, as providers report it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CostUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached_input_tokens: Option<u64>,
    /// A cost the provider itself reported, in micro-USD.
    pub reported_cost_micros: Option<u64>,
}

/// Where a cost figure came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CostBasis {
    Reported,
    ListPrice { read_on: &'static str },
    Configured,
}

/// A cost in micro-USD and the basis it rests on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estimate {
    pub micros: u64,
    pub basis: CostBasis,
}

impl Estimate {
    /// The words that say what the number is: a provider's own figure, a list
    /// price with the date it was read, or the user's configured prices.
    pub fn label(&self) -> String {
        match &self.basis {
            CostBasis::Reported => "reported by the provider".to_owned(),
            CostBasis::ListPrice { read_on } => format!("estimated (list price, {read_on})"),
            CostBasis::Configured => "estimated (configured price)".to_owned(),
        }
    }
}

const MTOK: u128 = 1_000_000;

/// `tokens * price / 1M`, rounded to the nearest micro-USD and saturating.
fn charge(tokens: u64, micros_per_mtok: u64) -> u64 {
    let product = u128::from(tokens) * u128::from(micros_per_mtok);
    u64::try_from((product + MTOK / 2) / MTOK).unwrap_or(u64::MAX)
}

/// The cost of `usage` on `model`, or `None` when it cannot be stated.
///
/// A provider-reported cost is returned as is. Otherwise the price is the
/// user's override per field, falling back to the catalogue's list price.
/// Input and output prices must both be known; cached input tokens need a
/// cached price. Any missing price is `None`, never a zero.
pub fn cost(model: &str, usage: &CostUsage, overrides: &PriceOverrides) -> Option<Estimate> {
    if let Some(micros) = usage.reported_cost_micros {
        return Some(Estimate {
            micros,
            basis: CostBasis::Reported,
        });
    }
    let list = crate::model_info(model).and_then(|info| info.price);
    let input = overrides
        .input_micros_per_mtok
        .or(list.map(|p| p.input_micros_per_mtok))?;
    let output = overrides
        .output_micros_per_mtok
        .or(list.map(|p| p.output_micros_per_mtok))?;
    let cached = usage
        .cached_input_tokens
        .unwrap_or(0)
        .min(usage.input_tokens);
    let cached_charge = if cached == 0 {
        0
    } else {
        let rate = overrides
            .cached_input_micros_per_mtok
            .or(list.and_then(|p| p.cached_input_micros_per_mtok))?;
        charge(cached, rate)
    };
    let micros = charge(usage.input_tokens - cached, input)
        .saturating_add(cached_charge)
        .saturating_add(charge(usage.output_tokens, output));
    let configured = overrides.input_micros_per_mtok.is_some()
        || overrides.output_micros_per_mtok.is_some()
        || overrides.cached_input_micros_per_mtok.is_some();
    let basis = match (configured, list) {
        (true, _) | (false, None) => CostBasis::Configured,
        (false, Some(price)) => CostBasis::ListPrice {
            read_on: price.read_on,
        },
    };
    Some(Estimate { micros, basis })
}
