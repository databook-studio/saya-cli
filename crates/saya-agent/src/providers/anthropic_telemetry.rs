//! The thinking control an Anthropic-wire body carries, read back for telemetry.

/// The thinking control the finalized body carries, read back from the body
/// itself rather than inferred from configuration. A mode without its matching
/// control is not a measurement and is reported as absent.
pub(super) fn thinking_telemetry(body: &serde_json::Value) -> Option<saya_types::ThinkingSpanData> {
    use saya_types::{ThinkingEffort, ThinkingMode, ThinkingSpanData};
    let thinking = body.get("thinking")?;
    let mode = match thinking.get("type").and_then(serde_json::Value::as_str)? {
        "adaptive" => ThinkingMode::Adaptive,
        "enabled" => ThinkingMode::Enabled,
        _ => return None,
    };
    let budget_tokens = thinking
        .get("budget_tokens")
        .and_then(serde_json::Value::as_u64)
        .and_then(|budget| u32::try_from(budget).ok());
    let effort = body
        .get("output_config")
        .and_then(|config| config.get("effort"))
        .and_then(serde_json::Value::as_str)
        .and_then(|effort| match effort {
            "low" => Some(ThinkingEffort::Low),
            "medium" => Some(ThinkingEffort::Medium),
            "high" => Some(ThinkingEffort::High),
            _ => None,
        });
    match mode {
        ThinkingMode::Adaptive if effort.is_some() && budget_tokens.is_none() => {
            Some(ThinkingSpanData {
                mode,
                budget_tokens,
                effort,
            })
        }
        ThinkingMode::Enabled if budget_tokens.is_some() && effort.is_none() => {
            Some(ThinkingSpanData {
                mode,
                budget_tokens,
                effort,
            })
        }
        _ => None,
    }
}
