//! The default model per protocol: the single copy both the first-run key
//! choice and the setup prompt read. Every default is a catalogue row.

use crate::AiProvider;

/// The default model for a provider.
pub const fn default_model(provider: AiProvider) -> &'static str {
    match provider {
        AiProvider::Ollama => "qwen2.5-coder:14b",
        AiProvider::OpenaiCompatible | AiProvider::Openai => "gpt-4o-mini",
        AiProvider::Anthropic => "claude-sonnet-4-5",
        AiProvider::Gemini => "gemini-2.5-flash",
        AiProvider::Bedrock => "amazon.nova-lite-v1:0",
    }
}
