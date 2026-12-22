//! Resolving `provider = "<preset>"`: the preset fills what no layer stated,
//! a stated value wins, and the five protocol names resolve as they always did.

use saya_config::{
    AiProvider, ConfigError, ConfigFile, ConnectionsFile, ResolutionInput, ResolvedAi,
    ResolvedConfig, ResolvedEndpoint, SecretRef, resolve,
};

fn resolve_toml(toml: &str) -> Result<ResolvedConfig, ConfigError> {
    resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml(toml).expect("fixture parses")),
    )
}

fn resolved(toml: &str) -> ResolvedConfig {
    resolve_toml(toml).expect("fixture resolves")
}

fn env(name: &str) -> Option<SecretRef> {
    Some(SecretRef::Env { env: name.into() })
}

#[test]
fn a_preset_alone_fills_protocol_url_key_and_model() {
    let ai = resolved("[ai]\nprovider = \"groq\"\n").ai;
    assert_eq!(ai.provider, AiProvider::OpenaiCompatible);
    assert_eq!(ai.preset, Some("groq"));
    assert_eq!(
        ai.base_url.as_deref(),
        Some("https://api.groq.com/openai/v1")
    );
    assert_eq!(ai.api_key, env("GROQ_API_KEY"));
    assert_eq!(ai.model, saya_config::preset("groq").expect("groq").model);
}

#[test]
fn a_stated_base_url_key_and_model_win_over_the_preset() {
    let ai = resolved(
        "[ai]\nprovider = \"groq\"\nbase_url = \"http://proxy.invalid/v1\"\nmodel = \"mine\"\n\
         api_key = { env = \"MY_KEY\" }\n",
    )
    .ai;
    assert_eq!(ai.preset, Some("groq"));
    assert_eq!(ai.base_url.as_deref(), Some("http://proxy.invalid/v1"));
    assert_eq!(ai.api_key, env("MY_KEY"));
    assert_eq!(ai.model, "mine");
}

#[test]
fn only_the_unstated_fields_come_from_the_preset() {
    let ai = resolved("[ai]\nprovider = \"zai\"\nbase_url = \"http://proxy.invalid/v4\"\n").ai;
    assert_eq!(ai.base_url.as_deref(), Some("http://proxy.invalid/v4"));
    assert_eq!(ai.api_key, env("ZAI_API_KEY"));
}

#[test]
fn an_endpoint_naming_a_preset_resolves_from_that_preset() {
    let config = resolved(
        "[ai]\nprovider = \"ollama\"\nmodel = \"local\"\n\n\
         [[ai.endpoints]]\nname = \"fast\"\nprovider = \"cerebras\"\n\n\
         [[ai.endpoints]]\nname = \"pinned\"\nprovider = \"mistral\"\nmodel = \"m\"\n\
         base_url = \"http://proxy.invalid/v1\"\napi_key = { env = \"OTHER\" }\n",
    );
    let fast = &config.endpoints["fast"];
    assert_eq!(fast.provider, AiProvider::OpenaiCompatible);
    assert_eq!(fast.preset, Some("cerebras"));
    assert_eq!(fast.base_url.as_deref(), Some("https://api.cerebras.ai/v1"));
    assert_eq!(fast.api_key, env("CEREBRAS_API_KEY"));
    assert_ne!(
        fast.model, "local",
        "the [ai] model belongs to another provider"
    );
    let pinned = &config.endpoints["pinned"];
    assert_eq!(pinned.preset, Some("mistral"));
    assert_eq!(pinned.base_url.as_deref(), Some("http://proxy.invalid/v1"));
    assert_eq!(pinned.api_key, env("OTHER"));
    assert_eq!(pinned.model, "m");
}

#[test]
fn each_protocol_name_resolves_to_exactly_what_it_did_before() {
    let base = resolved("").ai;
    for protocol in [
        AiProvider::Ollama,
        AiProvider::OpenaiCompatible,
        AiProvider::Openai,
        AiProvider::Anthropic,
        AiProvider::Gemini,
    ] {
        let config = resolved(&format!("[ai]\nprovider = \"{}\"\n", protocol.as_str()));
        let expected = ResolvedAi {
            provider: protocol,
            ..base.clone()
        };
        assert_eq!(config.ai, expected, "{}", protocol.as_str());
        assert_eq!(
            config.endpoints["orchestrator"],
            ResolvedEndpoint {
                name: "orchestrator".into(),
                provider: protocol,
                preset: None,
                model: expected.model.clone(),
                base_url: None,
                api_key: None,
                api: saya_config::OpenAiApi::Chat,
                description: None,
            },
            "{}",
            protocol.as_str()
        );
    }
}

#[test]
fn an_unknown_provider_is_a_typed_error_listing_the_accepted_names() {
    let from_env = resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_process_env([("SAYA_PROVIDER", "nope")]),
    )
    .expect_err("unknown provider");
    let ConfigError::UnknownProvider { name, accepted } = from_env else {
        panic!("expected UnknownProvider, got {from_env:?}");
    };
    assert_eq!(name, "nope");
    for known in ["ollama", "openai_compatible", "groq", "openrouter", "zai"] {
        assert!(accepted.contains(known), "{known} missing from {accepted}");
    }
    let from_file = ConfigFile::from_toml("[ai]\nprovider = \"nope\"\n").expect_err("rejected");
    assert!(from_file.to_string().contains("groq"), "{from_file}");
}
