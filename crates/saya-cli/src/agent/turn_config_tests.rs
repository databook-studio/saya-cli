//! A session that moved onto a named preset's endpoint runs with that
//! preset's key, never the key of the provider it left.

use saya_config::{
    AiProvider, ConfigFile, ConnectionsFile, ResolutionInput, ResolvedAi, SecretRef, resolve,
};

use super::{PromptOverrides, effective_ai};

const GROQ: &str = "https://api.groq.com/openai/v1";

fn base(config: &str) -> ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(config).expect("fixture parses"));
    resolve(input).expect("fixture resolves").ai
}

fn env(name: &str) -> Option<SecretRef> {
    Some(SecretRef::Env { env: name.into() })
}

fn on(endpoint: &str) -> PromptOverrides {
    PromptOverrides {
        provider: Some(AiProvider::OpenaiCompatible),
        endpoint: Some(endpoint.into()),
        endpoint_bound: true,
        ..PromptOverrides::default()
    }
}

#[test]
fn moving_onto_a_preset_endpoint_takes_the_presets_key() {
    let ai = effective_ai(
        &base("[ai]\nprovider = \"openai\"\napi_key = { env = \"OPENAI_API_KEY\" }\n"),
        &on(GROQ),
    );
    assert_eq!(ai.api_key, env("GROQ_API_KEY"));
    assert_eq!(ai.preset, Some("groq"));
    assert_eq!(ai.base_url.as_deref(), Some(GROQ));
}

#[test]
fn a_config_already_on_the_preset_keeps_its_own_key() {
    let ai = effective_ai(
        &base("[ai]\nprovider = \"groq\"\napi_key = { env = \"MY_GROQ\" }\n"),
        &on(GROQ),
    );
    assert_eq!(ai.api_key, env("MY_GROQ"));
}

#[test]
fn an_endpoint_no_preset_names_leaves_the_key_alone() {
    let ai = effective_ai(
        &base("[ai]\nprovider = \"openai\"\napi_key = { env = \"OPENAI_API_KEY\" }\n"),
        &on("https://gateway.example/v1"),
    );
    assert_eq!(ai.api_key, env("OPENAI_API_KEY"));
    assert_eq!(ai.preset, None);
}

/// A loopback port can be a gateway or a tunnel to a hosted service, so only
/// Ollama on loopback counts as local. Finding an OpenAI-compatible runtime on
/// loopback does not change that: sharing stays the user's explicit call.
#[test]
fn an_openai_compatible_loopback_endpoint_is_still_not_local() {
    use super::{is_local_endpoint, query_data_allowed_for_endpoint};
    for url in [
        "http://127.0.0.1:1234/v1",
        "http://localhost:8080/v1",
        "http://[::1]:8000/v1",
    ] {
        assert!(
            !is_local_endpoint(AiProvider::OpenaiCompatible, Some(url)),
            "{url}"
        );
        assert!(
            !query_data_allowed_for_endpoint(AiProvider::OpenaiCompatible, Some(url), false),
            "{url}"
        );
        assert!(
            query_data_allowed_for_endpoint(AiProvider::OpenaiCompatible, Some(url), true),
            "{url}"
        );
    }
    assert!(is_local_endpoint(
        AiProvider::Ollama,
        Some("http://127.0.0.1:11434")
    ));
}
