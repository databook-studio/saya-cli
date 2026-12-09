//! Table integrity: the properties every row must hold.

use super::{all_models, default_model, model_info, models_for};
use crate::AiProvider;

#[test]
fn ids_are_unique() {
    let mut seen = Vec::new();
    for info in all_models() {
        assert!(!seen.contains(&info.id), "duplicate row for {}", info.id);
        seen.push(info.id);
    }
    assert!(seen.len() >= 34, "the catalogue lost rows: {}", seen.len());
}

#[test]
fn stated_numbers_are_positive_and_consistent() {
    for info in all_models() {
        assert!(
            info.context_window_tokens.is_some_and(|w| w > 0),
            "{}",
            info.id
        );
        if let (Some(window), Some(out)) = (info.context_window_tokens, info.max_output_tokens) {
            assert!(out > 0 && out <= window, "{} output cap", info.id);
        }
        if let Some(price) = info.price {
            assert!(price.input_micros_per_mtok > 0, "{}", info.id);
            assert!(price.output_micros_per_mtok > 0, "{}", info.id);
            assert!(price.read_on.len() == 10, "{} price date", info.id);
        }
    }
}

#[test]
fn every_default_model_is_a_catalogue_row() {
    for provider in [
        AiProvider::Ollama,
        AiProvider::Openai,
        AiProvider::OpenaiCompatible,
        AiProvider::Anthropic,
        AiProvider::Gemini,
        AiProvider::Bedrock,
    ] {
        assert!(
            model_info(default_model(provider)).is_some(),
            "{provider:?}"
        );
    }
}

#[test]
fn a_vendor_protocol_lists_only_that_vendors_rows() {
    let ids = |protocol, preset| {
        models_for(protocol, preset)
            .iter()
            .map(|info| info.id)
            .collect::<Vec<_>>()
    };
    let openai = ids(AiProvider::Openai, None);
    assert!(openai.contains(&"gpt-4o") && !openai.iter().any(|id| id.starts_with("claude")));
    let anthropic = ids(AiProvider::Anthropic, None);
    assert!(anthropic.iter().all(|id| id.starts_with("claude")) && !anthropic.is_empty());
    let gemini = ids(AiProvider::Gemini, None);
    assert!(gemini.iter().all(|id| id.starts_with("gemini")) && !gemini.is_empty());
    let ollama = ids(AiProvider::Ollama, None);
    assert!(ollama.contains(&"llama3.1") && !ollama.iter().any(|id| id.starts_with("gemini")));
    assert_eq!(
        ids(AiProvider::OpenaiCompatible, Some("zai")),
        vec![
            "glm-5.3",
            "glm-5.3-flash",
            "glm-5.2",
            "glm-5.1",
            "glm-5",
            "glm-4.7",
            "glm-4.6",
            "glm-4.5"
        ]
    );
}

#[test]
fn a_gateway_without_a_preset_lists_every_row_once() {
    let all = all_models().count();
    assert_eq!(models_for(AiProvider::OpenaiCompatible, None).len(), all);
    assert_eq!(
        models_for(AiProvider::OpenaiCompatible, Some("my-own-gateway")).len(),
        all,
        "a name that is no preset is any endpoint"
    );
}

fn preset_ids(preset: &str) -> Vec<&'static str> {
    models_for(AiProvider::OpenaiCompatible, Some(preset))
        .iter()
        .map(|info| info.id)
        .collect()
}

#[test]
fn a_preset_lists_its_default_and_none_of_another_vendors_rows() {
    let groq = preset_ids("groq");
    assert!(groq.contains(&"llama-3.3-70b-versatile"), "{groq:?}");
    assert!(
        groq.iter()
            .all(|id| !id.starts_with("glm-") && !id.starts_with("gpt") && !id.contains(':')),
        "no row another vendor serves: {groq:?}"
    );
    assert_eq!(groq, vec!["llama-3.3-70b-versatile"]);
}

#[test]
fn every_gateway_preset_lists_its_own_default() {
    for row in crate::PRESETS
        .iter()
        .filter(|row| row.protocol == AiProvider::OpenaiCompatible)
    {
        assert!(
            preset_ids(row.name).contains(&row.model),
            "{} lacks its default {}",
            row.name,
            row.model
        );
    }
}

#[test]
fn a_default_the_catalogue_lacks_states_nothing_it_does_not_know() {
    let rows = models_for(AiProvider::OpenaiCompatible, Some("openrouter"));
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].id, "openai/gpt-4o-mini");
    assert_eq!(rows[0].context_window_tokens, None);
    assert_eq!(rows[0].price, None);
}

#[test]
fn a_claude_model_on_vertex_resolves_as_the_anthropic_row() {
    let plain = model_info("claude-sonnet-4-5").expect("row");
    let dated = model_info("claude-sonnet-4-5@20250929").expect("vertex version suffix");
    assert_eq!(dated, plain);
    assert_eq!(
        super::context_window_tokens("claude-sonnet-4-5@20250929"),
        Some(200_000)
    );
    assert_eq!(
        super::accepts_images("claude-haiku-4-5@20251001"),
        Some(true)
    );
    assert!(
        super::cost(
            "claude-opus-5@20260101",
            &Default::default(),
            &Default::default()
        )
        .is_some()
    );
}

#[test]
fn a_version_suffix_matches_only_claude_ids() {
    assert!(model_info("gemini-2.5-flash@001").is_none());
    assert!(model_info("claude-unknown-9@20260101").is_none());
    assert_eq!(
        model_info("gemini-2.5-flash").map(|i| i.id),
        Some("gemini-2.5-flash")
    );
}
