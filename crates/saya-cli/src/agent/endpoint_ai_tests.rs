use saya_config::{
    AiProvider, ConfigFile, ConnectionsFile, ResolutionInput, ResolvedConfig, SecretRef, resolve,
};

use super::endpoint_ai;

fn resolved(toml: &str) -> ResolvedConfig {
    let config = ConfigFile::from_toml(toml).expect("the config parses");
    resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(config)).expect("resolves")
}

const POOL: &str = "[ai]\nprovider = 'anthropic'\nmodel = 'main'\nsmall_model = 'tiny'\n\
context_window_tokens = 1000000\naccepts_images = true\nprice_input_per_mtok = 1.0\n\
api_key = { env = 'MAIN_KEY' }\n\n\
[[ai.endpoints]]\nname = 'deep'\nmodel = 'deeper'\napi_key = { env = 'DEEP_KEY' }\n\n\
[[ai.endpoints]]\nname = 'local'\nprovider = 'ollama'\nmodel = 'qwen'\n\
base_url = 'http://localhost:11434'\n\n\
[[ai.endpoints]]\nname = 'same'\n";

#[test]
fn an_endpoint_on_the_same_route_changes_the_model_and_the_key() {
    let config = resolved(POOL);
    let ai = endpoint_ai(&config.ai, &config.endpoints["deep"]);
    assert_eq!(ai.provider, AiProvider::Anthropic);
    assert_eq!(ai.model, "deeper");
    assert_eq!(
        ai.api_key,
        Some(SecretRef::Env {
            env: "DEEP_KEY".into()
        })
    );
    assert_eq!(
        ai.small_model.as_deref(),
        Some("tiny"),
        "same route keeps it"
    );
}

#[test]
fn a_cross_provider_endpoint_takes_its_own_route_and_drops_route_bound_settings() {
    let config = resolved(POOL);
    let ai = endpoint_ai(&config.ai, &config.endpoints["local"]);
    assert_eq!(ai.provider, AiProvider::Ollama);
    assert_eq!(ai.model, "qwen");
    assert_eq!(ai.base_url.as_deref(), Some("http://localhost:11434"));
    assert_eq!(ai.small_model, None);
    assert!(ai.cloud.is_none());
}

#[test]
fn a_declared_window_prices_and_images_stay_with_the_model_they_were_stated_for() {
    let config = resolved(POOL);
    let moved = endpoint_ai(&config.ai, &config.endpoints["deep"]);
    assert_eq!(moved.context_window_tokens, None);
    assert_eq!(moved.accepts_images, None);
    assert_eq!(moved.prices, saya_config::PriceOverrides::default());
    let same = endpoint_ai(&config.ai, &config.endpoints["same"]);
    assert_eq!(same.model, "main");
    assert_eq!(same.context_window_tokens, Some(1_000_000));
    assert_eq!(same.accepts_images, Some(true));
}
