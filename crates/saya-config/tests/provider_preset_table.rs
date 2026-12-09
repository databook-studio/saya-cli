//! The provider preset table: every row's protocol, base URL, key variable
//! and default model, and the shape rules the config spelling relies on.

use saya_config::{AiProvider, PRESETS, ProviderName, accepted_names, preset};

/// name, display, protocol, base URL, key variable.
const EXPECTED: [(&str, &str, AiProvider, &str, &str); 16] = [
    (
        "openai",
        "OpenAI",
        AiProvider::Openai,
        "https://api.openai.com/v1",
        "OPENAI_API_KEY",
    ),
    (
        "anthropic",
        "Anthropic",
        AiProvider::Anthropic,
        "https://api.anthropic.com/v1",
        "ANTHROPIC_API_KEY",
    ),
    (
        "gemini",
        "Gemini",
        AiProvider::Gemini,
        "https://generativelanguage.googleapis.com/v1beta",
        "GEMINI_API_KEY",
    ),
    (
        "openrouter",
        "OpenRouter",
        AiProvider::OpenaiCompatible,
        "https://openrouter.ai/api/v1",
        "OPENROUTER_API_KEY",
    ),
    (
        "deepseek",
        "DeepSeek",
        AiProvider::OpenaiCompatible,
        "https://api.deepseek.com/v1",
        "DEEPSEEK_API_KEY",
    ),
    (
        "groq",
        "Groq",
        AiProvider::OpenaiCompatible,
        "https://api.groq.com/openai/v1",
        "GROQ_API_KEY",
    ),
    (
        "mistral",
        "Mistral",
        AiProvider::OpenaiCompatible,
        "https://api.mistral.ai/v1",
        "MISTRAL_API_KEY",
    ),
    (
        "xai",
        "xAI",
        AiProvider::OpenaiCompatible,
        "https://api.x.ai/v1",
        "XAI_API_KEY",
    ),
    (
        "together",
        "Together",
        AiProvider::OpenaiCompatible,
        "https://api.together.xyz/v1",
        "TOGETHER_API_KEY",
    ),
    (
        "fireworks",
        "Fireworks",
        AiProvider::OpenaiCompatible,
        "https://api.fireworks.ai/inference/v1",
        "FIREWORKS_API_KEY",
    ),
    (
        "cerebras",
        "Cerebras",
        AiProvider::OpenaiCompatible,
        "https://api.cerebras.ai/v1",
        "CEREBRAS_API_KEY",
    ),
    (
        "zai",
        "Z.ai",
        AiProvider::OpenaiCompatible,
        "https://api.z.ai/api/paas/v4",
        "ZAI_API_KEY",
    ),
    (
        "moonshot",
        "Moonshot",
        AiProvider::OpenaiCompatible,
        "https://api.moonshot.ai/v1",
        "MOONSHOT_API_KEY",
    ),
    (
        "huggingface",
        "Hugging Face",
        AiProvider::OpenaiCompatible,
        "https://router.huggingface.co/v1",
        "HF_TOKEN",
    ),
    // A cloud route has no shared host: the resource root is the user's.
    (
        "azure",
        "Azure OpenAI",
        AiProvider::OpenaiCompatible,
        "",
        "AZURE_OPENAI_API_KEY",
    ),
    // Likewise: the host follows from the location, so the row has no URL.
    (
        "vertex",
        "Google Vertex AI",
        AiProvider::Gemini,
        "",
        "GOOGLE_OAUTH_ACCESS_TOKEN",
    ),
];

#[test]
fn every_preset_row_states_its_protocol_url_key_and_model() {
    assert_eq!(PRESETS.len(), EXPECTED.len(), "one row per provider");
    for (name, display, protocol, base_url, key_env) in EXPECTED {
        let row = preset(name).unwrap_or_else(|| panic!("{name} has a row"));
        assert_eq!(row.display, display, "{name}");
        assert_eq!(row.protocol, protocol, "{name}");
        assert_eq!(row.base_url, base_url, "{name}");
        assert_eq!(row.key_env, key_env, "{name}");
        assert!(!row.model.trim().is_empty(), "{name} needs a default model");
    }
}

#[test]
fn preset_names_are_unique_lowercase_and_never_a_new_protocol() {
    let mut seen = std::collections::BTreeSet::new();
    for row in PRESETS {
        assert!(seen.insert(row.name), "{} is listed twice", row.name);
        assert_eq!(row.name, row.name.to_lowercase(), "{}", row.name);
        assert!(
            row.name.chars().all(|c| c.is_ascii_alphanumeric()),
            "{}",
            row.name
        );
        assert!(
            row.base_url.starts_with("https://")
                || (row.base_url.is_empty() && row.cloud.is_some()),
            "{}",
            row.name
        );
        assert_ne!(row.protocol, AiProvider::Ollama, "{}", row.name);
    }
}

#[test]
fn the_three_vendor_protocol_names_keep_their_plain_meaning() {
    for name in [
        "openai",
        "anthropic",
        "gemini",
        "ollama",
        "openai_compatible",
    ] {
        let parsed = ProviderName::parse(name).expect(name);
        assert!(parsed.preset().is_none(), "{name} stays a plain protocol");
        assert_eq!(Some(parsed.protocol()), AiProvider::parse(name), "{name}");
    }
}

#[test]
fn accepted_names_list_every_protocol_and_preset_once() {
    let listed = accepted_names();
    let names: Vec<&str> = listed.split(", ").collect();
    for name in [
        "ollama",
        "openai_compatible",
        "openai",
        "anthropic",
        "gemini",
        "bedrock",
        "groq",
        "zai",
    ] {
        assert_eq!(names.iter().filter(|n| **n == name).count(), 1, "{name}");
    }
    // Six protocol names; three presets share a protocol name.
    assert_eq!(names.len(), 6 + PRESETS.len() - 3);
}

/// The first-run key table and the preset table describe the same providers;
/// a hosted key's endpoint and model must not drift between them.
#[test]
fn the_first_run_key_table_agrees_with_the_preset_table() {
    for key in saya_config::KEYS {
        let row = PRESETS
            .iter()
            .find(|row| row.key_env == key.env)
            .unwrap_or_else(|| panic!("{} has a preset row", key.env));
        assert_eq!(row.protocol, key.provider, "{}", key.env);
        assert_eq!(row.model, key.model, "{}", key.env);
        if let Some(base_url) = key.base_url {
            assert_eq!(row.base_url, base_url, "{}", key.env);
        }
    }
}
