// Bare `/model` and `/provider` list what can be chosen, and a typed preset
// name sets the preset's protocol, endpoint and model.

fn message(action: SessionAction) -> String {
    match action {
        SessionAction::Message(words) => words,
        other => panic!("expected a message, got {other:?}"),
    }
}

#[test]
fn bare_provider_prints_the_numbered_list_with_presets_and_the_current_mark() {
    let mut state = SessionState::new("test", None, "gpt-4o");
    state.provider = "openai".into();
    let said = message(state.apply(SlashCommand::Provider(None), &[]));
    assert!(said.starts_with("Providers:"), "{said}");
    assert!(said.contains("groq") && said.contains("openai_compatible"), "{said}");
    assert!(said.contains(" *"), "the provider in force is starred: {said}");
    assert!(said.contains("Choose one with `/provider <name>`."), "{said}");
}

#[test]
fn bare_model_prints_the_numbered_catalogue_for_the_protocol() {
    let mut state = SessionState::new("test", None, "claude-opus-5");
    state.provider = "anthropic".into();
    let said = message(state.apply(SlashCommand::Model(None), &[]));
    assert!(said.starts_with("Models:"), "{said}");
    assert!(said.contains("claude-opus-5"), "{said}");
    assert!(!said.contains("gpt-4o"), "another vendor's rows stay out: {said}");
    assert!(said.contains("Choose one with `/model <name>`."), "{said}");
}

#[test]
fn a_typed_preset_name_sets_protocol_endpoint_and_default_model() {
    let mut state = SessionState::new("test", None, "gpt-4o");
    let said = message(state.apply(SlashCommand::Provider(Some("groq".into())), &[]));
    assert_eq!(state.provider, "openai_compatible");
    assert_eq!(
        state.provider_endpoint.as_deref(),
        Some("https://api.groq.com/openai/v1")
    );
    assert!(state.provider_endpoint_bound);
    assert_eq!(state.model, "llama-3.3-70b-versatile");
    assert!(said.contains("groq") && said.contains("GROQ_API_KEY"), "{said}");
}

#[test]
fn a_typed_protocol_name_behaves_as_before() {
    let mut state = SessionState::new("test", None, "gpt-4o");
    state.provider_endpoint = Some("http://x".into());
    let said = message(state.apply(SlashCommand::Provider(Some("anthropic".into())), &[]));
    assert_eq!(said, "Provider: anthropic");
    assert_eq!(state.provider, "anthropic");
    assert_eq!(state.provider_endpoint, None);
    assert_eq!(state.model, "gpt-4o");
}

#[test]
fn an_unknown_provider_is_refused_and_names_the_accepted_ones() {
    let mut state = SessionState::new("test", None, "gpt-4o");
    let SessionAction::Error(words) = state.apply(SlashCommand::Provider(Some("nope".into())), &[])
    else {
        panic!("expected an error");
    };
    assert!(words.starts_with("Unsupported provider: nope."), "{words}");
    assert!(words.contains("groq"), "{words}");
    assert_eq!(state.provider, "ollama");
}

#[test]
fn a_cloud_preset_is_not_a_session_switch_and_points_at_the_config() {
    let mut state = SessionState::new("test", None, "gpt-4o");
    state.provider = "openai".into();
    let action = state.apply(SlashCommand::Provider(Some("azure".into())), &[]);
    let SessionAction::Error(said) = action else {
        panic!("expected an error, got {action:?}");
    };
    assert!(said.contains("[ai.cloud]") && said.contains("config.toml"), "{said}");
    assert_eq!(state.provider, "openai", "the session did not move");
    assert_eq!(state.provider_endpoint, None);
    assert_eq!(state.model, "gpt-4o");
}

#[test]
fn every_cloud_route_points_the_line_front_at_the_setup_that_asks_its_questions() {
    for name in ["azure", "bedrock", "vertex"] {
        let mut state = SessionState::new("test", None, "gpt-4o");
        state.provider = "openai".into();
        let action = state.apply(SlashCommand::Provider(Some(name.into())), &[]);
        let SessionAction::Error(said) = action else {
            panic!("{name}: expected guidance, got {action:?}");
        };
        assert!(said.contains(&format!("saya setup {name}")), "{said}");
        assert!(!said.to_lowercase().contains("hand-edit"), "{said}");
        assert_eq!(state.provider, "openai", "{name}: the session did not move");
        assert_eq!(state.provider_endpoint, None);
    }
}
