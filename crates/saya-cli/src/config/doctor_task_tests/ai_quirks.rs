// --- ai: provider quirks that apply to the configured route and model ---

fn quirk_checks(toml: &str) -> Vec<TaskCheck> {
    let runtime = runtime_from(toml, "", BTreeMap::new());
    readiness(&runtime, DoctorTask::Ai, Path::new("/"))
        .checks
        .into_iter()
        .filter(|check| check.name == "quirk")
        .collect()
}

#[test]
fn ai_lists_the_quirks_that_apply_to_the_configured_route_and_model() {
    let checks = quirk_checks(
        "[ai]\nprovider = \"openai_compatible\"\nmodel = \"deepseek/deepseek-chat\"\n\
         base_url = \"https://openrouter.ai/api/v1\"\n",
    );
    let details: Vec<&str> = checks.iter().map(|check| check.detail.as_str()).collect();
    assert_eq!(details.len(), 3, "{details:?}");
    assert!(details[0].starts_with("openrouter-reasoning-replay: "), "{details:?}");
    assert!(details[1].starts_with("openrouter-nested-reasoning-effort: "), "{details:?}");
    assert!(details[2].starts_with("openrouter-attribution-headers: "), "{details:?}");
    assert!(details[0].contains("OpenRouter"), "the reason is shown: {details:?}");
    assert!(checks.iter().all(|check| check.status == CheckStatus::Ok));
}

#[test]
fn ai_lists_nothing_when_no_quirk_applies() {
    let checks = quirk_checks(
        "[ai]\nprovider = \"openai_compatible\"\nmodel = \"deepseek-chat\"\n\
         base_url = \"https://gateway.example/v1\"\n",
    );
    assert!(checks.is_empty(), "{checks:?}");
}

#[test]
fn ai_names_the_openai_protocol_for_a_native_openai_provider() {
    let checks = quirk_checks("[ai]\nprovider = \"openai\"\nmodel = \"gpt-5\"\n");
    assert_eq!(checks.len(), 1, "{checks:?}");
    assert!(checks[0].detail.starts_with("openai-native-no-reasoning-replay: "));
}

#[test]
fn ai_names_the_anthropic_wire_for_a_claude_model_on_vertex() {
    let vertex = quirk_checks("[ai]\nprovider = \"vertex\"\nmodel = \"claude-opus-5@20260101\"\n");
    let native = quirk_checks("[ai]\nprovider = \"anthropic\"\nmodel = \"claude-opus-5@20260101\"\n");
    assert!(!native.is_empty(), "the control row applies: {native:?}");
    assert_eq!(vertex, native);
    let gemini = quirk_checks("[ai]\nprovider = \"vertex\"\nmodel = \"gemini-2.5-flash\"\n");
    let studio = quirk_checks("[ai]\nprovider = \"gemini\"\nmodel = \"gemini-2.5-flash\"\n");
    assert_eq!(gemini, studio);
}
