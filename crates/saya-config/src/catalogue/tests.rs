//! Table integrity: the properties every row must hold.

use super::{all_models, default_model, model_info};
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
    ] {
        assert!(
            model_info(default_model(provider)).is_some(),
            "{provider:?}"
        );
    }
}
