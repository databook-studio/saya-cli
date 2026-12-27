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
mod price_book;
mod rows_anthropic;
mod rows_bedrock;
mod rows_google_ollama;
mod rows_openai;
mod rows_zai;

#[cfg(test)]
mod tests;

pub use cost::{CostBasis, CostUsage, Estimate, PriceOverrides, cost};
pub use defaults::default_model;
pub use model_info::{ListPrice, ModelInfo};
pub use price_book::PriceBook;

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
    // Bedrock ids are not served by any gateway list, so they stay out of
    // `all_models` (which a gateway without a preset lists whole).
    let find = |id: &str| {
        all_models()
            .chain(rows_bedrock::ROWS.iter())
            .find(|info| info.id == id)
    };
    find(model).or_else(|| find(vertex_claude_base(model)?))
}

/// The Anthropic id behind a Claude model named the Vertex way
/// (`claude-sonnet-4-5@20250929`): the version suffix after `@` is Vertex's, so
/// the model's facts are the Anthropic row of the same name. `None` for any id
/// that is not a Claude id with such a suffix.
fn vertex_claude_base(model: &str) -> Option<&str> {
    let (base, version) = model.split_once('@')?;
    let claude = base
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("claude-"));
    (claude && !version.is_empty()).then_some(base)
}

/// Context window in tokens for a model identifier, matched exactly.
///
/// `None` means "not known" rather than a reported zero. The answer is
/// consumed when an unset `[ai] context_byte_budget` is derived from the window
/// (see `resolve.rs`); a user-declared window always overrides the catalogue.
pub fn context_window_tokens(model: &str) -> Option<u64> {
    model_info(model)?.context_window_tokens
}

/// The suffixes a gateway adds to a model id to choose where it is served.
/// They change no fact about the model, unlike a tag or `:free` and `:extended`,
/// which can.
const ROUTING_VARIANTS: [&str; 4] = ["floor", "nitro", "online", "exacto"];

/// `model` without a routing variant suffix.
pub fn routed_base(model: &str) -> &str {
    match model.rsplit_once(':') {
        Some((base, variant)) if ROUTING_VARIANTS.contains(&variant) => base,
        _ => model,
    }
}

/// The catalogue rows each gateway preset serves, by preset name. A preset
/// absent here serves no catalogued row: it lists only its own default model,
/// because the catalogue holds no fact about what else it hosts.
const PRESET_ROWS: &[(&str, &[ModelInfo])] = &[("zai", rows_zai::ROWS)];

/// The rows that apply to a wire protocol (and, for a gateway, a preset), in
/// catalogue order. A vendor protocol lists that vendor's rows; a named preset
/// lists the rows it serves plus its own default model (unknown window and
/// price when the catalogue has no row for it); a gateway with no preset can
/// serve any model, so it lists every row.
pub fn models_for(protocol: AiProvider, preset: Option<&str>) -> Vec<ModelInfo> {
    let gemini = |info: &&ModelInfo| info.id.starts_with("gemini");
    match (protocol, preset) {
        (AiProvider::Openai, _) => rows_openai::ROWS.to_vec(),
        (AiProvider::Anthropic, _) => rows_anthropic::ROWS.to_vec(),
        (AiProvider::Bedrock, _) => rows_bedrock::ROWS.to_vec(),
        (AiProvider::Gemini, _) => rows_google_ollama::ROWS
            .iter()
            .filter(gemini)
            .copied()
            .collect(),
        (AiProvider::Ollama, _) => rows_google_ollama::ROWS
            .iter()
            .filter(|info| !gemini(info))
            .copied()
            .collect(),
        (AiProvider::OpenaiCompatible, Some(name)) => match crate::preset(name) {
            Some(row) => preset_models(name, row.model),
            None => all_models().copied().collect(),
        },
        (AiProvider::OpenaiCompatible, None) => all_models().copied().collect(),
    }
}

/// A preset's served rows, then its default when they do not already include it.
fn preset_models(name: &str, default: &'static str) -> Vec<ModelInfo> {
    let mut rows: Vec<ModelInfo> = PRESET_ROWS
        .iter()
        .filter(|(preset, _)| *preset == name)
        .flat_map(|(_, rows)| rows.iter().copied())
        .collect();
    if !rows.iter().any(|info| info.id == default) {
        rows.push(
            model_info(default)
                .copied()
                .unwrap_or(ModelInfo::unknown(default)),
        );
    }
    rows
}

/// Whether the catalogue states that a model accepts images, matched exactly.
/// `None` is "not stated", never a guess.
pub fn accepts_images(model: &str) -> Option<bool> {
    model_info(model)?.accepts_images
}
