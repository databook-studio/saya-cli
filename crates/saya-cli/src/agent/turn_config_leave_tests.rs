//! A key is stated for a provider: it never follows a session that started on
//! a preset over to a different provider or host.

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

fn groq() -> ResolvedAi {
    base("[ai]\nprovider = \"groq\"\n")
}

fn to(provider: AiProvider) -> PromptOverrides {
    PromptOverrides {
        provider: Some(provider),
        ..PromptOverrides::default()
    }
}

#[test]
fn preset_to_openai_takes_the_vendors_key() {
    let ai = effective_ai(&groq(), &to(AiProvider::Openai));
    assert_eq!(ai.api_key, env("OPENAI_API_KEY"));
    assert_eq!(ai.preset, None);
    assert_eq!(ai.base_url, None);
}

#[test]
fn preset_to_anthropic_and_gemini_take_their_vendors_keys() {
    let ai = effective_ai(&groq(), &to(AiProvider::Anthropic));
    assert_eq!(ai.api_key, env("ANTHROPIC_API_KEY"));
    assert_eq!(ai.preset, None);
    let ai = effective_ai(&groq(), &to(AiProvider::Gemini));
    assert_eq!(ai.api_key, env("GEMINI_API_KEY"));
}

#[test]
fn preset_to_ollama_carries_no_key() {
    let ai = effective_ai(&groq(), &to(AiProvider::Ollama));
    assert_eq!(ai.api_key, None);
    assert_eq!(ai.preset, None);
}

#[test]
fn preset_to_plain_openai_compatible_never_carries_the_presets_key() {
    // `/provider openai_compatible` binds the session with its endpoint cleared.
    let overrides = PromptOverrides {
        endpoint_bound: true,
        ..to(AiProvider::OpenaiCompatible)
    };
    let ai = effective_ai(&groq(), &overrides);
    assert_ne!(ai.api_key, env("GROQ_API_KEY"));
    assert_eq!(ai.api_key, None);
    assert_eq!(ai.preset, None);
}

#[test]
fn a_stated_key_on_a_preset_session_does_not_follow_either() {
    let stated = base("[ai]\nprovider = \"groq\"\napi_key = { env = \"MY_GROQ\" }\n");
    let ai = effective_ai(&stated, &to(AiProvider::Openai));
    assert_eq!(ai.api_key, env("OPENAI_API_KEY"));
    assert_eq!(ai.preset, None);
}

#[test]
fn preset_to_an_unnamed_endpoint_drops_the_key() {
    let overrides = PromptOverrides {
        provider: Some(AiProvider::OpenaiCompatible),
        endpoint: Some("https://gateway.example/v1".into()),
        endpoint_bound: true,
        ..PromptOverrides::default()
    };
    let ai = effective_ai(&groq(), &overrides);
    assert_eq!(ai.api_key, None);
    assert_eq!(ai.preset, None);
}

#[test]
fn preset_to_another_preset_takes_that_presets_key() {
    let overrides = PromptOverrides {
        provider: Some(AiProvider::OpenaiCompatible),
        endpoint: Some("https://api.deepseek.com/v1".into()),
        endpoint_bound: true,
        ..PromptOverrides::default()
    };
    let ai = effective_ai(&groq(), &overrides);
    assert_eq!(ai.api_key, env("DEEPSEEK_API_KEY"));
    assert_eq!(ai.preset, Some("deepseek"));
}

#[test]
fn preset_to_the_same_preset_keeps_the_configured_key() {
    let stated = base("[ai]\nprovider = \"groq\"\napi_key = { env = \"MY_GROQ\" }\n");
    let overrides = PromptOverrides {
        provider: Some(AiProvider::OpenaiCompatible),
        endpoint: Some(GROQ.into()),
        endpoint_bound: true,
        ..PromptOverrides::default()
    };
    let ai = effective_ai(&stated, &overrides);
    assert_eq!(ai.api_key, env("MY_GROQ"));
    assert_eq!(ai.preset, Some("groq"));
    let ai = effective_ai(&stated, &PromptOverrides::default());
    assert_eq!(ai.api_key, env("MY_GROQ"));
}

#[test]
fn a_config_with_no_preset_keeps_its_key_across_a_switch() {
    let plain = base("[ai]\nprovider = \"openai\"\napi_key = { env = \"MY_KEY\" }\n");
    let ai = effective_ai(&plain, &to(AiProvider::Anthropic));
    assert_eq!(ai.api_key, env("MY_KEY"));
    assert_eq!(ai.preset, None);
}

#[test]
fn the_missing_key_line_names_the_new_providers_variable() {
    let resolver = saya_config::MapSecretResolver::new(std::collections::BTreeMap::new());
    let ai = effective_ai(&groq(), &to(AiProvider::Openai));
    assert_eq!(
        crate::agent::missing_key::unavailable(&ai, &resolver).as_deref(),
        Some("no API key for openai: set OPENAI_API_KEY (or saya config key set openai)")
    );
}

/// `small_model` names a model on the configured endpoint, so a session that
/// moves to another provider or host falls back to the main model rather than
/// sending a name the new endpoint never heard of.
#[test]
fn moving_provider_drops_the_small_model_and_staying_keeps_it() {
    let base = base("[ai]\nprovider = \"groq\"\nsmall_model = \"tiny\"\n");
    let moved = effective_ai(&base, &to(AiProvider::Openai));
    assert_eq!(moved.small_model, None);
    let stayed = effective_ai(&base, &PromptOverrides::default());
    assert_eq!(stayed.small_model.as_deref(), Some("tiny"));
}

#[test]
fn leaving_a_cloud_preset_drops_its_cloud_table_with_the_preset() {
    let azure = base(
        "[ai]\nprovider = \"azure\"\nbase_url = \"https://r.openai.azure.com\"\n\
         [ai.cloud]\napi_version = \"2024-10-21\"\n",
    );
    assert!(azure.cloud.is_some());
    let ai = effective_ai(&azure, &to(AiProvider::Openai));
    assert_eq!(ai.preset, None);
    assert_eq!(ai.cloud, None);
}

/// A closed guided setup re-seeds the session's provider, endpoint and model
/// from the cloud route it wrote; the route's preset and `[ai.cloud]` table
/// stay with the swapped runtime, so the session does not run half a route.
#[test]
fn a_reseeded_session_keeps_the_cloud_route_the_setup_wrote() {
    let azure = base(
        "[ai]\nprovider = \"azure\"\nmodel = \"my-deploy\"\n\
         base_url = \"https://r.openai.azure.com\"\n[ai.cloud]\napi_version = \"2024-10-21\"\n",
    );
    let reseeded = PromptOverrides {
        provider: Some(AiProvider::OpenaiCompatible),
        model: Some("my-deploy".into()),
        endpoint: Some("https://r.openai.azure.com".into()),
        endpoint_bound: true,
        ..PromptOverrides::default()
    };
    let ai = effective_ai(&azure, &reseeded);
    assert_eq!(ai.preset, Some("azure"));
    assert_eq!(
        ai.cloud
            .as_ref()
            .and_then(|cloud| cloud.api_version.as_deref()),
        Some("2024-10-21")
    );
    assert_eq!(ai.api_key, env("AZURE_OPENAI_API_KEY"));
}
