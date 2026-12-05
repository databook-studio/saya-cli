//! The catalogue folded the old window table: every model it knew keeps the
//! window it had, and lookup stays exact-match.

use saya_config::{all_models, context_window_tokens, model_info};

/// The complete pre-catalogue table, written out so a change to any window is
/// a visible edit to this test, not a silent one in the data.
const OLD_TABLE: &[(&str, u64)] = &[
    ("glm-5.3", 1_048_576),
    ("glm-5.3-flash", 1_048_576),
    ("glm-5.2", 1_048_576),
    ("glm-5.1", 204_800),
    ("glm-5", 204_800),
    ("glm-4.7", 204_800),
    ("glm-4.6", 204_800),
    ("glm-4.5", 131_072),
    ("gpt-4o", 128_000),
    ("gpt-4o-mini", 128_000),
    ("gpt-4.1", 1_047_576),
    ("gpt-4.1-mini", 1_047_576),
    ("gpt-4.1-nano", 1_047_576),
    ("gpt-5", 400_000),
    ("gpt-5-mini", 400_000),
    ("gpt-5-nano", 400_000),
    ("o3", 200_000),
    ("o3-mini", 200_000),
    ("o4-mini", 200_000),
    ("claude-opus-5", 1_000_000),
    ("claude-sonnet-5", 1_000_000),
    ("claude-haiku-4-5", 200_000),
    ("claude-opus-4-5", 200_000),
    ("claude-sonnet-4-5", 200_000),
    ("gemini-2.5-pro", 1_048_576),
    ("gemini-2.5-flash", 1_048_576),
    ("gemini-2.5-flash-lite", 1_048_576),
    ("qwen2.5-coder", 32_768),
    ("qwen2.5-coder:14b", 32_768),
    ("qwen2.5-coder:32b", 32_768),
    ("qwen3", 40_960),
    ("llama3.1", 128_000),
    ("llama3.1:8b", 128_000),
    ("llama3.1:70b", 128_000),
];

#[test]
fn every_old_window_is_unchanged() {
    for (model, tokens) in OLD_TABLE {
        assert_eq!(context_window_tokens(model), Some(*tokens), "{model}");
    }
    assert_eq!(all_models().count(), OLD_TABLE.len(), "rows added or lost");
}

#[test]
fn unknown_model_has_no_facts_at_all() {
    assert_eq!(context_window_tokens("gateway-only-model"), None);
    assert!(model_info("gateway-only-model").is_none());
    assert!(model_info("").is_none());
}

#[test]
fn lookup_is_exact_never_prefix_or_case() {
    for variant in [
        "glm-5.2-1m-context",
        "GLM-5.2",
        "glm-5.",
        "glm-5.2 ",
        "gpt-4",
    ] {
        assert_eq!(context_window_tokens(variant), None, "{variant}");
        assert!(model_info(variant).is_none(), "{variant}");
    }
}

#[test]
fn unstated_facts_are_unknown_not_guessed() {
    let info = model_info("gpt-4.1-nano").expect("row exists");
    assert!(info.price.is_none(), "the vendor page states no price");
    let info = model_info("glm-5.3-flash").expect("row exists");
    let price = info.price.expect("priced");
    assert_eq!(price.read_on, "2026-12-05");
}
