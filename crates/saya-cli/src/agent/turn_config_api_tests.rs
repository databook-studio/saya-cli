//! The OpenAI request protocol follows a session's per-prompt overrides: a
//! Responses-only model asked for mid-session goes over Responses, a moved
//! route starts from its own default, and an operator's explicit choice
//! survives a model change on the same route.

use saya_config::{
    AiProvider, ConfigFile, ConnectionsFile, OpenAiApi, ResolutionInput, ResolvedAi, resolve,
};

use super::{PromptOverrides, effective_ai};

fn base(config: &str) -> ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(config).expect("fixture parses"));
    resolve(input).expect("fixture resolves").ai
}

fn model(name: &str) -> PromptOverrides {
    PromptOverrides {
        model: Some(name.into()),
        ..PromptOverrides::default()
    }
}

#[test]
fn a_responses_only_model_asked_for_mid_session_goes_over_responses() {
    let ai = effective_ai(
        &base("[ai]\nprovider = \"openai\"\nmodel = \"gpt-5\"\n"),
        &model("o3-pro"),
    );
    assert_eq!(ai.api, OpenAiApi::Responses);
}

#[test]
fn an_ordinary_model_change_keeps_the_operators_api() {
    let explicit = base("[ai]\nprovider = \"openai\"\napi = \"responses\"\n");
    assert_eq!(
        effective_ai(&explicit, &model("gpt-5")).api,
        OpenAiApi::Responses
    );
    let chat = base("[ai]\nprovider = \"openai\"\n");
    assert_eq!(effective_ai(&chat, &model("gpt-5")).api, OpenAiApi::Chat);
}

#[test]
fn moving_to_another_provider_starts_from_that_providers_default() {
    let explicit = base("[ai]\nprovider = \"openai\"\napi = \"responses\"\n");
    let moved = PromptOverrides {
        provider: Some(AiProvider::OpenaiCompatible),
        ..PromptOverrides::default()
    };
    assert_eq!(effective_ai(&explicit, &moved).api, OpenAiApi::Chat);
}
