//! The bundled model catalogue: one table of facts per model identifier.
//!
//! Compaction needs a context window, cost needs a price, setup needs a default
//! model. They were three tables; they are one now. Lookup is exact-match, never
//! by prefix, because `glm-5.2` and `glm-5.2-1m-context` share a prefix and
//! differ enormously. A field the vendor's own page does not state is `None`
//! ("unknown"), never a guess and never zero. Nothing here touches the network:
//! the catalogue is data compiled into the binary, and a user states anything
//! it lacks (or disagrees with) in `[ai]`.

use crate::AiProvider;

mod cost;
mod defaults;
mod model_info;
mod rows_anthropic;
mod rows_google_ollama;
mod rows_openai;
mod rows_zai;

#[cfg(test)]
mod tests;

pub use cost::{CostBasis, CostUsage, Estimate, PriceOverrides, cost};
pub use defaults::default_model;
pub use model_info::{ListPrice, ModelInfo};

/// The vendor groups, in presentation order. Each group names its source page
/// next to its rows.
const GROUPS: &[&[ModelInfo]] = &[
    rows_zai::ROWS,
    rows_openai::ROWS,
    rows_anthropic::ROWS,
    rows_google_ollama::ROWS,
];

/// Every catalogued model, in group order.
pub fn all_models() -> impl Iterator<Item = &'static ModelInfo> {
    GROUPS.iter().flat_map(|group| group.iter())
}

/// The catalogue row for a model identifier, matched exactly. `None` means the
/// catalogue does not know the model, which is the normal case for a gateway
/// serving a name of its own.
pub fn model_info(model: &str) -> Option<&'static ModelInfo> {
    all_models().find(|info| info.id == model)
}

/// Context window in tokens for a model identifier, matched exactly.
///
/// `None` means "not known" rather than a reported zero. The answer is
/// consumed when an unset `[ai] context_byte_budget` is derived from the window
/// (see `resolve.rs`); a user-declared window always overrides the catalogue.
pub fn context_window_tokens(model: &str) -> Option<u64> {
    model_info(model)?.context_window_tokens
}

/// The rows that apply to a wire protocol (and, for a gateway, a preset), in
/// catalogue order. A vendor protocol lists that vendor's rows; Z.ai's preset
/// lists its own; any other gateway can serve any model, so it lists every row.
pub fn models_for(protocol: AiProvider, preset: Option<&str>) -> Vec<&'static ModelInfo> {
    let gemini = |info: &&ModelInfo| info.id.starts_with("gemini");
    match (protocol, preset) {
        (AiProvider::Openai, _) => rows_openai::ROWS.iter().collect(),
        (AiProvider::Anthropic, _) => rows_anthropic::ROWS.iter().collect(),
        (AiProvider::Gemini, _) => rows_google_ollama::ROWS.iter().filter(gemini).collect(),
        (AiProvider::Ollama, _) => rows_google_ollama::ROWS
            .iter()
            .filter(|info| !gemini(info))
            .collect(),
        (AiProvider::OpenaiCompatible, Some("zai")) => rows_zai::ROWS.iter().collect(),
        (AiProvider::OpenaiCompatible, _) => all_models().collect(),
    }
}
