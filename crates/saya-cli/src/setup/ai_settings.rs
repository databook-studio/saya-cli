//! The advanced `[ai]` settings a host may read and write: an allowlist, the
//! type each one has, how a resolved value is shown, and how a JSON value
//! becomes the one `config.toml` line that sets it. Nothing outside this
//! table is ever read or written through it, and none of it is a secret.

use saya_config::ResolvedAi;
use serde_json::{Value, json};

use super::user_ai::Wanted;

/// What a setting holds; a value of another kind is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Text,
    Number,
    Count,
    Flag,
}

/// The allowlist, in the order it is listed: `[ai]` key and kind.
pub(crate) const ALLOWED: [(&str, Kind); 17] = [
    ("small_model", Kind::Text),
    ("temperature", Kind::Number),
    ("max_output_tokens", Kind::Count),
    ("context_window_tokens", Kind::Count),
    ("accepts_images", Kind::Flag),
    ("price_input_per_mtok", Kind::Number),
    ("price_output_per_mtok", Kind::Number),
    ("price_cached_input_per_mtok", Kind::Number),
    ("api", Kind::Text),
    ("timeout_seconds", Kind::Count),
    ("request_timeout_seconds", Kind::Count),
    ("reasoning_effort", Kind::Text),
    ("show_thinking", Kind::Flag),
    ("compaction", Kind::Text),
    ("compaction_trigger_percent", Kind::Count),
    ("allow_data_sharing", Kind::Flag),
    ("app_attribution", Kind::Flag),
];

/// The allowlist entry for a wire path (`ai.temperature`).
pub(crate) fn lookup(path: &str) -> Option<(&'static str, Kind)> {
    let key = path.strip_prefix("ai.")?;
    ALLOWED.iter().copied().find(|(name, _)| *name == key)
}

/// The change that sets `key` to `value`, or removes it for `null`.
pub(crate) fn wanted(key: &'static str, kind: Kind, value: &Value) -> Result<Wanted, String> {
    if value.is_null() {
        return Ok((key, None, None));
    }
    let toml_value = match kind {
        Kind::Text => toml::Value::String(
            value
                .as_str()
                .ok_or_else(|| format!("ai.{key} must be a string"))?
                .to_owned(),
        ),
        Kind::Number => match value.as_f64() {
            Some(number) if number.is_finite() => toml::Value::Float(number),
            _ => return Err(format!("ai.{key} must be a number")),
        },
        Kind::Count => value
            .as_u64()
            .and_then(|count| i64::try_from(count).ok())
            .map(toml::Value::Integer)
            .ok_or_else(|| format!("ai.{key} must be a whole number, zero or more"))?,
        Kind::Flag => toml::Value::Boolean(
            value
                .as_bool()
                .ok_or_else(|| format!("ai.{key} must be true or false"))?,
        ),
    };
    let shown = match &toml_value {
        toml::Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    Ok((key, Some(toml_value.to_string()), Some(shown)))
}

fn dollars(micros: Option<u64>) -> Value {
    micros.map_or(Value::Null, |micros| json!(micros as f64 / 1_000_000.0))
}

/// The value in force for an allowlisted key, as JSON (`null`: none stated).
pub(crate) fn current(ai: &ResolvedAi, key: &str) -> Value {
    match key {
        "small_model" => json!(ai.small_model),
        "temperature" => format!("{}", ai.temperature)
            .parse::<f64>()
            .map_or(Value::Null, |number| json!(number)),
        "max_output_tokens" => json!(ai.max_output_tokens),
        "context_window_tokens" => json!(ai.context_window_tokens),
        "accepts_images" => json!(ai.accepts_images),
        "price_input_per_mtok" => dollars(ai.prices.input_micros_per_mtok),
        "price_output_per_mtok" => dollars(ai.prices.output_micros_per_mtok),
        "price_cached_input_per_mtok" => dollars(ai.prices.cached_input_micros_per_mtok),
        "api" => json!(ai.api.as_str()),
        "timeout_seconds" => json!(ai.timeout_seconds),
        "request_timeout_seconds" => json!(ai.request_timeout_seconds),
        "reasoning_effort" => json!(ai.reasoning_effort.map(|effort| effort.as_str())),
        "show_thinking" => json!(ai.show_thinking),
        "compaction" => json!(ai.compaction.as_str()),
        "compaction_trigger_percent" => json!(ai.compaction_trigger_percent),
        "allow_data_sharing" => json!(ai.allow_data_sharing),
        "app_attribution" => json!(ai.app_attribution),
        _ => Value::Null,
    }
}
