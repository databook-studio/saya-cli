use super::ModelInfo;

// Google model pages (ai.google.dev/gemini-api/docs/models/<id>). Gemini
// prices vary by prompt size and are not recorded: unknown, not guessed.
//
// Ollama library pages (ollama.com/library/<model>): the default serving
// window a model starts with. A user may raise it with num_ctx, so this is a
// conservative floor, not a promise about every deployment. Local models have
// no list price.
// Image input (`accepts_images`): the library pages list "Text" as the only
// input for llama3.1, qwen2.5-coder and qwen3 (ollama.com/library/llama3.1,
// /qwen2.5-coder, /qwen3), read 2026-12-07. The Gemini model overview states
// no input modalities, so the Gemini rows stay unknown.
pub(super) const ROWS: &[ModelInfo] = &[
    ModelInfo::window("gemini-2.5-pro", 1_048_576),
    ModelInfo::window("gemini-2.5-flash", 1_048_576),
    ModelInfo::window("gemini-2.5-flash-lite", 1_048_576),
    ModelInfo::window("qwen2.5-coder", 32_768).images(false),
    ModelInfo::window("qwen2.5-coder:14b", 32_768).images(false),
    ModelInfo::window("qwen2.5-coder:32b", 32_768).images(false),
    ModelInfo::window("qwen3", 40_960).images(false),
    ModelInfo::window("llama3.1", 128_000).images(false),
    ModelInfo::window("llama3.1:8b", 128_000).images(false),
    ModelInfo::window("llama3.1:70b", 128_000).images(false),
];
