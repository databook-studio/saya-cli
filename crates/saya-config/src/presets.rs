//! The provider preset table: data only.
//!
//! A preset names a hosted provider so a config can say `provider = "groq"`
//! instead of choosing a wire protocol and looking up a base URL and key
//! variable. Each row carries the wire protocol Saya speaks to it, its default
//! base URL, the conventional API-key environment variable, and a default
//! model. No row introduces new wire code: every protocol is one of the
//! existing [`AiProvider`] values.

use crate::{AiProvider, CloudRoute, default_model};

/// One provider preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderPreset {
    /// The config spelling: lowercase, unique, never a wire-protocol name
    /// other than the three vendors that are their own protocol.
    pub name: &'static str,
    /// The name shown in prompts and diagnostics.
    pub display: &'static str,
    /// The wire protocol used to talk to the provider.
    pub protocol: AiProvider,
    /// The base URL used when no layer states one; empty on a cloud route whose
    /// host is the user's own resource.
    pub base_url: &'static str,
    /// The conventional environment variable holding the API key.
    pub key_env: &'static str,
    /// The model used when no layer states one.
    pub model: &'static str,
    /// The cloud this preset routes through, when it needs `[ai.cloud]`.
    pub cloud: Option<crate::CloudRoute>,
}

/// Every preset, in presentation order.
///
/// `openai`, `anthropic` and `gemini` are also wire-protocol names, which
/// always resolve as the plain protocol (no preset values applied); their rows
/// exist so setup and the docs list them with the same key variable.
pub const PRESETS: &[ProviderPreset] = &[
    // Base URL: https://platform.openai.com/docs/api-reference
    ProviderPreset {
        name: "openai",
        display: "OpenAI",
        protocol: AiProvider::Openai,
        base_url: "https://api.openai.com/v1",
        key_env: "OPENAI_API_KEY",
        model: default_model(AiProvider::Openai),
        cloud: None,
    },
    // Base URL: https://docs.anthropic.com/en/api/overview
    ProviderPreset {
        name: "anthropic",
        display: "Anthropic",
        protocol: AiProvider::Anthropic,
        base_url: "https://api.anthropic.com/v1",
        key_env: "ANTHROPIC_API_KEY",
        model: default_model(AiProvider::Anthropic),
        cloud: None,
    },
    // Base URL: https://ai.google.dev/gemini-api/docs
    ProviderPreset {
        name: "gemini",
        display: "Gemini",
        protocol: AiProvider::Gemini,
        base_url: "https://generativelanguage.googleapis.com/v1beta",
        key_env: "GEMINI_API_KEY",
        model: default_model(AiProvider::Gemini),
        cloud: None,
    },
    // Base URL: https://openrouter.ai/docs/api-reference/overview
    ProviderPreset {
        name: "openrouter",
        display: "OpenRouter",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "https://openrouter.ai/api/v1",
        key_env: "OPENROUTER_API_KEY",
        model: "openai/gpt-4o-mini",
        cloud: None,
    },
    // Base URL: https://api-docs.deepseek.com/
    ProviderPreset {
        name: "deepseek",
        display: "DeepSeek",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "https://api.deepseek.com/v1",
        key_env: "DEEPSEEK_API_KEY",
        model: "deepseek-chat",
        cloud: None,
    },
    // Base URL: https://console.groq.com/docs/openai
    ProviderPreset {
        name: "groq",
        display: "Groq",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "https://api.groq.com/openai/v1",
        key_env: "GROQ_API_KEY",
        model: "llama-3.3-70b-versatile",
        cloud: None,
    },
    // Base URL: https://docs.mistral.ai/api/
    ProviderPreset {
        name: "mistral",
        display: "Mistral",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "https://api.mistral.ai/v1",
        key_env: "MISTRAL_API_KEY",
        model: "mistral-large-latest",
        cloud: None,
    },
    // Base URL: https://docs.x.ai/docs/api-reference
    ProviderPreset {
        name: "xai",
        display: "xAI",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "https://api.x.ai/v1",
        key_env: "XAI_API_KEY",
        model: "grok-4",
        cloud: None,
    },
    // Base URL: https://docs.together.ai/docs/openai-api-compatibility
    ProviderPreset {
        name: "together",
        display: "Together",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "https://api.together.xyz/v1",
        key_env: "TOGETHER_API_KEY",
        model: "meta-llama/Llama-3.3-70B-Instruct-Turbo",
        cloud: None,
    },
    // Base URL: https://docs.fireworks.ai/tools-sdks/openai-compatibility
    ProviderPreset {
        name: "fireworks",
        display: "Fireworks",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "https://api.fireworks.ai/inference/v1",
        key_env: "FIREWORKS_API_KEY",
        model: "accounts/fireworks/models/llama-v3p3-70b-instruct",
        cloud: None,
    },
    // Base URL: https://inference-docs.cerebras.ai/resources/openai
    ProviderPreset {
        name: "cerebras",
        display: "Cerebras",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "https://api.cerebras.ai/v1",
        key_env: "CEREBRAS_API_KEY",
        model: "llama-3.3-70b",
        cloud: None,
    },
    // Base URL: https://docs.z.ai/api-reference/introduction
    ProviderPreset {
        name: "zai",
        display: "Z.ai",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "https://api.z.ai/api/paas/v4",
        key_env: "ZAI_API_KEY",
        model: "glm-4.6",
        cloud: None,
    },
    // Base URL: https://platform.moonshot.ai/docs/api/chat
    ProviderPreset {
        name: "moonshot",
        display: "Moonshot",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "https://api.moonshot.ai/v1",
        key_env: "MOONSHOT_API_KEY",
        model: "kimi-k2-0905-preview",
        cloud: None,
    },
    // Base URL: https://huggingface.co/docs/inference-providers/index
    ProviderPreset {
        name: "huggingface",
        display: "Hugging Face",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "https://router.huggingface.co/v1",
        key_env: "HF_TOKEN",
        model: "meta-llama/Llama-3.3-70B-Instruct",
        cloud: None,
    },
    // An Azure OpenAI resource: the base URL is `https://<resource>.openai.azure.com`,
    // so it is the user's to state; the model is the deployment name.
    // Docs: https://learn.microsoft.com/azure/ai-services/openai/reference
    ProviderPreset {
        name: "azure",
        display: "Azure OpenAI",
        protocol: AiProvider::OpenaiCompatible,
        base_url: "",
        key_env: "AZURE_OPENAI_API_KEY",
        model: "gpt-4o-mini",
        cloud: Some(CloudRoute::Azure),
    },
    // Google Vertex AI: the host follows from `[ai.cloud] location`, and the
    // credentials are application default credentials or a ready token; the
    // key variable is the conventional one for such a token. A Claude model
    // name selects the Anthropic wire on the same route.
    // Docs: https://cloud.google.com/vertex-ai/generative-ai/docs
    ProviderPreset {
        name: "vertex",
        display: "Google Vertex AI",
        protocol: AiProvider::Gemini,
        base_url: "",
        key_env: "GOOGLE_OAUTH_ACCESS_TOKEN",
        model: "gemini-2.5-flash",
        cloud: Some(CloudRoute::Vertex),
    },
];

/// The preset with this config name, if any.
pub fn preset(name: &str) -> Option<&'static ProviderPreset> {
    PRESETS.iter().find(|row| row.name == name)
}
