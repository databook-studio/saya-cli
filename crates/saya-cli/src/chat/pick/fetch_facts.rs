//! What an OpenRouter-style listing states beyond the id and the window:
//! whether the model reasons, and what it costs. Both are read from raw JSON
//! so an odd value is dropped rather than failing the listing.

use serde_json::Value;

/// `Some(true)` when `supported_parameters` names reasoning, `Some(false)`
/// when it is a list that does not, `None` when the listing has no such list.
pub(super) fn reasoning(supported: Option<&Value>) -> Option<bool> {
    let names = supported?.as_array()?;
    Some(
        names
            .iter()
            .filter_map(Value::as_str)
            .any(|name| matches!(name, "reasoning" | "reasoning_effort")),
    )
}

/// The `pricing` object (USD per token, as strings or numbers) as micro-USD
/// per million tokens: (input, output). A missing, negative or odd price
/// drops the pair.
pub(super) fn price(pricing: Option<&Value>) -> Option<(u64, u64)> {
    let pricing = pricing?;
    let micros = |key: &str| -> Option<u64> {
        let usd = match pricing.get(key)? {
            Value::String(text) => text.trim().parse::<f64>().ok()?,
            Value::Number(number) => number.as_f64()?,
            _ => return None,
        };
        (usd.is_finite() && usd >= 0.0).then(|| (usd * 1e12).round() as u64)
    };
    Some((micros("prompt")?, micros("completion")?))
}
