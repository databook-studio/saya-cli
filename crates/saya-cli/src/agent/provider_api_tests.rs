//! `api` picks the request protocol of an OpenAI-family provider: chat
//! completions stays the default, `responses` builds the Responses adapter, and
//! no other protocol reads the key.

use super::build;
use saya_config::{ConfigFile, ConnectionsFile, MapSecretResolver, ResolutionInput};

fn built_name(config: &str) -> String {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(config).expect("fixture parses"));
    let ai = saya_config::resolve(input).expect("fixture resolves").ai;
    let keys = ["OPENAI_API_KEY", "OPENROUTER_API_KEY", "GROQ_API_KEY"]
        .map(|name| (name.to_owned(), "test-key".to_owned()));
    build(
        &ai,
        &MapSecretResolver::new(keys),
        crate::spending::test_support::nobody(),
    )
    .expect("provider builds")
    .name()
    .to_owned()
}

#[test]
fn the_default_openai_family_provider_speaks_chat_completions() {
    for provider in ["openai", "openai_compatible", "openrouter", "groq"] {
        assert_eq!(
            built_name(&format!("[ai]\nprovider = \"{provider}\"\n")),
            "openai-compatible",
            "{provider}"
        );
    }
}

#[test]
fn api_responses_builds_the_responses_provider() {
    for provider in ["openai", "openai_compatible", "openrouter"] {
        assert_eq!(
            built_name(&format!(
                "[ai]\nprovider = \"{provider}\"\napi = \"responses\"\n"
            )),
            "openai-responses",
            "{provider}"
        );
    }
}

#[test]
fn a_responses_only_native_model_builds_the_responses_provider() {
    assert_eq!(
        built_name("[ai]\nprovider = \"openai\"\nmodel = \"gpt-5-codex\"\n"),
        "openai-responses"
    );
}

#[test]
fn other_protocols_are_unaffected() {
    for provider in ["anthropic", "gemini", "ollama"] {
        let name = built_name(&format!("[ai]\nprovider = \"{provider}\"\n"));
        assert!(!name.contains("responses"), "{provider}: {name}");
    }
}
