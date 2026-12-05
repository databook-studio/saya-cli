use super::ModelInfo;

// Google model pages (ai.google.dev/gemini-api/docs/models/<id>). Gemini
// prices vary by prompt size and are not recorded: unknown, not guessed.
//
// Ollama library pages (ollama.com/library/<model>): the default serving
// window a model starts with. A user may raise it with num_ctx, so this is a
// conservative floor, not a promise about every deployment. Local models have
// no list price.
pub(super) const ROWS: &[ModelInfo] = &[
    ModelInfo::window("gemini-2.5-pro", 1_048_576),
    ModelInfo::window("gemini-2.5-flash", 1_048_576),
    ModelInfo::window("gemini-2.5-flash-lite", 1_048_576),
    ModelInfo::window("qwen2.5-coder", 32_768),
    ModelInfo::window("qwen2.5-coder:14b", 32_768),
    ModelInfo::window("qwen2.5-coder:32b", 32_768),
    ModelInfo::window("qwen3", 40_960),
    ModelInfo::window("llama3.1", 128_000),
    ModelInfo::window("llama3.1:8b", 128_000),
    ModelInfo::window("llama3.1:70b", 128_000),
];
