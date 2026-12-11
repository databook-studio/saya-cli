//! The setup prompt offers each provider's default model from the one table
//! in `saya-config`, so the prompt and the first-run key choice cannot drift.

use std::io::Cursor;

use saya_config::{AiProvider, default_model};

use super::prompt::Prompter;
use super::prompt_provider::collect_provider;

/// Picks provider `number` and accepts every default, returning the model the
/// draft carries and the transcript.
fn accept_defaults(number: usize) -> (String, String) {
    // The compatible provider alone must state a base URL; the rest are blank.
    let script = if number == 3 {
        format!("{number}\n\nhttp://localhost:1\n\n")
    } else {
        format!("{number}\n\n\n\n")
    };
    let mut input = Cursor::new(script);
    let mut output = Vec::new();
    let mut prompter = Prompter::new(&mut input, &mut output);
    let Ok(Some(choice)) = collect_provider(&mut prompter) else {
        panic!("provider {number} was not collected");
    };
    (choice.draft.model, String::from_utf8(output).unwrap())
}

#[test]
fn every_offered_provider_defaults_to_the_shared_table_model() {
    for (number, provider) in [
        (1, AiProvider::Ollama),
        (2, AiProvider::Openai),
        (3, AiProvider::OpenaiCompatible),
        (4, AiProvider::Anthropic),
        (5, AiProvider::Gemini),
    ] {
        let expected = default_model(provider);
        let (model, out) = accept_defaults(number);
        assert!(!expected.is_empty(), "{provider:?} has a default model");
        assert_eq!(model, expected, "{provider:?}");
        assert!(
            out.contains(&format!("Model [{expected}]: ")),
            "{provider:?}"
        );
    }
}

#[test]
fn a_preset_is_offered_and_asks_for_its_own_key_variable() {
    let script = "8\n\n\n";
    let mut input = Cursor::new(script);
    let mut output = Vec::new();
    let mut prompter = Prompter::new(&mut input, &mut output);
    let Ok(Some(choice)) = collect_provider(&mut prompter) else {
        panic!("the groq preset was not collected");
    };
    let draft = choice.draft;
    let out = String::from_utf8(output).unwrap();
    let row = saya_config::preset("groq").expect("groq row");
    assert_eq!(draft.provider.preset(), Some(row));
    assert_eq!(draft.provider.as_str(), "groq");
    assert_eq!(draft.model, row.model);
    assert_eq!(draft.base_url, None, "the preset supplies the base URL");
    assert_eq!(draft.api_key_env.as_deref(), Some("GROQ_API_KEY"));
    assert!(out.contains("GROQ_API_KEY"), "{out}");
}

#[test]
fn the_menu_lists_every_preset_after_the_five_protocols() {
    let mut input = Cursor::new("\n");
    let mut output = Vec::new();
    let mut prompter = Prompter::new(&mut input, &mut output);
    let _ = collect_provider(&mut prompter);
    let out = String::from_utf8(output).unwrap();
    for row in saya_config::PRESETS
        .iter()
        .filter(|row| row.cloud.is_none())
    {
        assert!(out.contains(row.name), "{} missing from the menu", row.name);
    }
}

/// The cloud routes are offered after `skip`, so every earlier choice keeps
/// its number; their own questions are `prompt_cloud_tests`.
#[test]
fn the_menu_offers_the_cloud_routes_after_skip() {
    let mut input = Cursor::new("\n");
    let mut output = Vec::new();
    let mut prompter = Prompter::new(&mut input, &mut output);
    let _ = collect_provider(&mut prompter);
    let out = String::from_utf8(output).unwrap();
    let skip = out.find("skip").expect("skip is offered");
    for route in ["azure", "bedrock", "vertex"] {
        let at = out
            .find(&format!(") {route}"))
            .unwrap_or_else(|| panic!("{route}: {out}"));
        assert!(at > skip, "{route} follows skip:\n{out}");
    }
}

#[test]
fn skip_keeps_its_number_ahead_of_the_cloud_routes() {
    let mut input = Cursor::new("17\n");
    let mut output = Vec::new();
    let mut prompter = Prompter::new(&mut input, &mut output);
    assert!(matches!(collect_provider(&mut prompter), Ok(None)));
    let out = String::from_utf8(output).unwrap();
    assert!(out.contains("17") && out.contains("skip"), "{out}");
}
