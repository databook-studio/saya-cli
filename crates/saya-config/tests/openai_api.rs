//! `api = "chat" | "responses"` — which OpenAI request protocol a route speaks.
//!
//! Chat completions stays the default everywhere; `responses` is chosen only
//! by the operator or, on the native OpenAI route, for a model that has no
//! chat-completions endpoint.

use saya_config::{
    ConfigError, ConfigFile, ConnectionsFile, OpenAiApi, ResolutionInput, ResolvedConfig, resolve,
};

fn resolved(toml: &str) -> Result<ResolvedConfig, ConfigError> {
    let config = ConfigFile::from_toml(toml).expect("the config parses");
    resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(config))
}

#[test]
fn every_existing_route_defaults_to_chat() {
    for toml in [
        "[ai]\nprovider = 'openai'\nmodel = 'gpt-5'\n",
        "[ai]\nprovider = 'openai'\n",
        "[ai]\nprovider = 'openrouter'\nmodel = 'openai/o3-pro'\n",
        "[ai]\nprovider = 'openai_compatible'\nbase_url = 'http://localhost:1/v1'\nmodel = 'o3-pro'\n",
        "[ai]\nprovider = 'anthropic'\n",
        "[ai]\nprovider = 'ollama'\n",
        "",
    ] {
        assert_eq!(resolved(toml).unwrap().ai.api, OpenAiApi::Chat, "{toml}");
    }
}

#[test]
fn responses_is_used_when_the_operator_says_so() {
    for provider in ["openai", "openai_compatible", "openrouter"] {
        let toml = format!("[ai]\nprovider = '{provider}'\napi = 'responses'\n");
        assert_eq!(resolved(&toml).unwrap().ai.api, OpenAiApi::Responses);
    }
    let chat = resolved("[ai]\nprovider = 'openai'\nmodel = 'o3-pro'\napi = 'chat'\n").unwrap();
    assert_eq!(chat.ai.api, OpenAiApi::Chat, "an explicit chat wins");
}

#[test]
fn a_responses_only_model_on_the_native_route_defaults_to_responses() {
    for model in ["gpt-5-codex", "codex-mini-latest", "o1-pro", "o3-pro"] {
        let toml = format!("[ai]\nprovider = 'openai'\nmodel = '{model}'\n");
        assert_eq!(
            resolved(&toml).unwrap().ai.api,
            OpenAiApi::Responses,
            "{model}"
        );
    }
    let compatible = "[ai]\nprovider = 'openai_compatible'\nbase_url = 'https://api.openai.com/v1'\nmodel = 'o3-pro'\n";
    assert_eq!(resolved(compatible).unwrap().ai.api, OpenAiApi::Responses);
}

#[test]
fn a_gateway_never_defaults_to_responses() {
    let toml = "[ai]\nprovider = 'openai'\nbase_url = 'https://gateway.example.test/v1'\nmodel = 'o3-pro'\n";
    assert_eq!(resolved(toml).unwrap().ai.api, OpenAiApi::Chat);
}

#[test]
fn api_is_rejected_on_providers_that_do_not_speak_it() {
    for provider in ["anthropic", "gemini", "ollama"] {
        let toml = format!("[ai]\nprovider = '{provider}'\napi = 'chat'\n");
        let error = resolved(&toml).unwrap_err();
        assert!(
            matches!(error, ConfigError::ApiNotSupported { .. }),
            "{provider}: {error:?}"
        );
    }
}

#[test]
fn an_unknown_api_value_does_not_parse() {
    assert!(ConfigFile::from_toml("[ai]\napi = 'completions'\n").is_err());
}

#[test]
fn endpoints_inherit_an_explicit_api_and_may_override_it() {
    let config = resolved(
        "[ai]\nprovider = 'openai'\napi = 'responses'\n\
         [[ai.endpoints]]\nname = 'a'\n\
         [[ai.endpoints]]\nname = 'b'\napi = 'chat'\n\
         [[ai.endpoints]]\nname = 'c'\nprovider = 'openrouter'\n",
    )
    .unwrap();
    assert_eq!(config.endpoints["a"].api, OpenAiApi::Responses);
    assert_eq!(config.endpoints["b"].api, OpenAiApi::Chat);
    assert_eq!(
        config.endpoints["c"].api,
        OpenAiApi::Chat,
        "an endpoint naming its own provider does not inherit [ai]'s api"
    );
    assert_eq!(config.endpoints["orchestrator"].api, OpenAiApi::Responses);
}

#[test]
fn an_endpoint_model_override_recomputes_the_default() {
    let config = resolved(
        "[ai]\nprovider = 'openai'\nmodel = 'gpt-5'\n\
         [[ai.endpoints]]\nname = 'pro'\nmodel = 'o3-pro'\n",
    )
    .unwrap();
    assert_eq!(config.ai.api, OpenAiApi::Chat);
    assert_eq!(config.endpoints["pro"].api, OpenAiApi::Responses);
}

#[test]
fn an_endpoint_api_on_a_non_openai_provider_is_rejected() {
    let error = resolved(
        "[ai]\nprovider = 'openai'\n[[ai.endpoints]]\nname = 'a'\nprovider = 'anthropic'\napi = 'responses'\n",
    )
    .unwrap_err();
    assert!(
        matches!(error, ConfigError::ApiNotSupported { .. }),
        "{error:?}"
    );
}

#[test]
fn api_merges_across_layers_like_other_ai_keys() {
    let user = ConfigFile::from_toml("[ai]\nprovider = 'openai'\napi = 'responses'\n").unwrap();
    let project = ConfigFile::from_toml("[ai]\nmodel = 'gpt-5'\n").unwrap();
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(user)
        .with_project(project);
    assert_eq!(resolve(input).unwrap().ai.api, OpenAiApi::Responses);
}
