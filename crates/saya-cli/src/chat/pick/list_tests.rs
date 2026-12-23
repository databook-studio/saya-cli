use saya_config::AiProvider;

use super::{
    DISPLAY_ENTRIES, ListedModel, Listing, MAX_ENTRIES, ModelSource, PickKind, models, providers,
};
use crate::slash::SlashCommand;

fn source(protocol: AiProvider, preset: Option<&'static str>, current: &str) -> ModelSource {
    ModelSource {
        protocol,
        preset,
        current: current.to_owned(),
    }
}

fn values(list: &super::PickList) -> Vec<&str> {
    list.entries
        .iter()
        .map(|entry| entry.value.as_str())
        .collect()
}

#[test]
fn catalogue_models_come_first_with_window_and_price_or_unknown() {
    let src = source(AiProvider::Openai, None, "gpt-4o");
    let listed = Listing::Listed(vec!["zz-custom".into(), "gpt-4o".into()]);
    let list = models(&src, listed);
    let names = values(&list);
    assert_eq!(names.last(), Some(&"zz-custom"), "provider-only rows last");
    assert_eq!(names.iter().filter(|name| **name == "gpt-4o").count(), 1);
    let known = &list.entries[names.iter().position(|n| *n == "gpt-4o").unwrap()];
    assert_eq!(known.detail, "128K ctx · $2.50/$10.00 per 1M");
    let unknown = list.entries.last().unwrap();
    assert_eq!(unknown.detail, "window unknown · price unknown");
}

#[test]
fn a_window_without_a_price_says_the_price_is_unknown() {
    let list = models(
        &source(AiProvider::Ollama, None, "llama3.1"),
        Listing::Unsupported,
    );
    let row = list.entries.iter().find(|e| e.value == "llama3.1").unwrap();
    assert_eq!(row.detail, "128K ctx · price unknown");
    assert!(row.current && list.entries.iter().filter(|e| e.current).count() == 1);
}

#[test]
fn a_failed_listing_keeps_the_catalogue_and_states_one_reason_line() {
    let src = source(AiProvider::Openai, None, "gpt-4o");
    let list = models(&src, Listing::Failed("HTTP 401".into()));
    assert!(list.entries.iter().any(|entry| entry.value == "gpt-4o"));
    let note = list.note.expect("a reason");
    assert!(note.contains("HTTP 401") && !note.contains('\n'), "{note}");
}

#[test]
fn an_unsupported_listing_is_not_a_failure() {
    let src = source(AiProvider::Anthropic, None, "claude-opus-5");
    let list = models(&src, Listing::Unsupported);
    let note = list
        .note
        .expect("a line saying the catalogue is all there is");
    assert!(note.contains("catalogue"), "{note}");
    assert!(!note.contains("could not"), "{note}");
}

#[test]
fn the_list_is_capped_and_says_so() {
    let many = (0..MAX_ENTRIES * 2)
        .map(|n| format!("m{n}").into())
        .collect();
    let src = source(AiProvider::OpenaiCompatible, None, "m0");
    let list = models(&src, Listing::Listed(many));
    assert_eq!(list.entries.len(), MAX_ENTRIES);
    let note = list.note.unwrap();
    assert!(note.contains("more than"), "the cap is stated: {note}");
    assert!(note.contains(&MAX_ENTRIES.to_string()), "{note}");
}

#[test]
fn a_list_past_the_display_size_is_held_whole_and_says_how_many() {
    let many = (0..DISPLAY_ENTRIES + 300)
        .map(|n| format!("m{n}").into())
        .collect();
    let src = source(AiProvider::OpenaiCompatible, None, "m0");
    let list = models(&src, Listing::Listed(many));
    let held = list.entries.len();
    assert!(held >= DISPLAY_ENTRIES + 300, "every listed model is held");
    assert!(list.entries.iter().any(|e| e.value == "m499"));
    let note = list.note.expect("the display size is stated");
    assert!(note.contains(&held.to_string()), "{note}");
    assert!(note.contains(&DISPLAY_ENTRIES.to_string()), "{note}");
}

#[test]
fn the_provider_list_is_the_presets_plus_the_five_protocol_names() {
    let list = providers("openai", None);
    let names = values(&list);
    for protocol in [
        "ollama",
        "openai",
        "openai_compatible",
        "anthropic",
        "gemini",
    ] {
        assert!(names.contains(&protocol), "{protocol}");
    }
    assert!(names.contains(&"groq") && names.contains(&"openrouter"));
    let mut unique = names.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "no name listed twice");
    assert_eq!(list.entries.iter().filter(|e| e.current).count(), 1);
    assert!(list.entries.iter().find(|e| e.current).unwrap().value == "openai");
}

#[test]
fn a_session_on_a_preset_endpoint_marks_the_preset_current() {
    let list = providers("openai_compatible", Some("https://api.groq.com/openai/v1"));
    assert_eq!(
        list.entries
            .iter()
            .find(|e| e.current)
            .map(|e| e.value.as_str()),
        Some("groq")
    );
}

#[test]
fn choosing_an_entry_is_the_typed_command() {
    for (kind, typed) in [(PickKind::Model, "model"), (PickKind::Provider, "provider")] {
        let line = format!("/{typed} some-name");
        let parsed = crate::slash::parse_slash_command(&line).unwrap().unwrap();
        assert_eq!(kind.command("some-name"), parsed);
    }
    assert_eq!(
        PickKind::Model.command("x"),
        SlashCommand::Model(Some("x".into()))
    );
}

#[test]
fn a_failed_listing_for_a_preset_offers_only_what_that_preset_serves() {
    let src = source(
        AiProvider::OpenaiCompatible,
        Some("groq"),
        "llama-3.3-70b-versatile",
    );
    let list = models(&src, Listing::Failed("HTTP 401".into()));
    assert_eq!(values(&list), vec!["llama-3.3-70b-versatile"]);
    assert_eq!(list.entries[0].detail, "window unknown · price unknown");
    assert!(list.entries[0].current);
    assert!(list.note.expect("the reason").contains("HTTP 401"));
}

#[test]
fn a_listed_window_fills_a_provider_only_row_and_the_catalogue_still_wins() {
    let src = source(AiProvider::Openai, None, "gpt-4o");
    let sized = |id: &str, tokens| ListedModel {
        id: id.to_owned(),
        context_window_tokens: Some(tokens),
        ..ListedModel::default()
    };
    let list = models(
        &src,
        Listing::Listed(vec![sized("zz-custom", 200_000), sized("gpt-4o", 1_000)]),
    );
    let row = |name: &str| list.entries.iter().find(|e| e.value == name).unwrap();
    assert_eq!(row("zz-custom").detail, "200K ctx · price unknown");
    assert_eq!(row("gpt-4o").detail, "128K ctx · $2.50/$10.00 per 1M");
}

#[test]
fn the_cloud_routes_are_offered_after_every_hosted_preset() {
    let list = providers("openai", None);
    let names = values(&list);
    let last_preset = saya_config::PRESETS
        .iter()
        .filter(|row| row.cloud.is_none())
        .filter_map(|row| names.iter().position(|name| *name == row.name))
        .max()
        .expect("presets are listed");
    for route in ["azure", "bedrock", "vertex"] {
        let at = names.iter().position(|name| *name == route).expect(route);
        assert!(at > last_preset, "{route} follows the hosted presets");
    }
    for row in saya_config::PRESETS
        .iter()
        .filter(|row| row.cloud.is_none())
    {
        assert!(values(&list).contains(&row.name), "{}", row.name);
    }
}

#[test]
fn the_provider_list_offers_the_three_cloud_routes_with_what_each_needs() {
    let list = providers("openai", None);
    for (name, needs) in [
        ("azure", "deployment"),
        ("bedrock", "region"),
        ("vertex", "project"),
    ] {
        let row = list
            .entries
            .iter()
            .find(|entry| entry.value == name)
            .unwrap_or_else(|| panic!("{name} is not offered"));
        assert!(row.detail.contains(needs), "{name}: {}", row.detail);
        assert!(
            row.detail.contains(&format!("saya setup {name}")),
            "{}",
            row.detail
        );
    }
    assert_eq!(
        list.entries
            .iter()
            .filter(|entry| entry.value == "azure")
            .count(),
        1
    );
}

#[test]
fn a_session_on_bedrock_marks_the_bedrock_row_current() {
    let list = providers("bedrock", None);
    let current: Vec<&str> = list
        .entries
        .iter()
        .filter(|entry| entry.current)
        .map(|entry| entry.value.as_str())
        .collect();
    assert_eq!(current, ["bedrock"]);
}

#[test]
fn choosing_a_cloud_row_is_the_typed_provider_command() {
    assert_eq!(
        PickKind::Provider.command("vertex"),
        SlashCommand::Provider(Some("vertex".into()))
    );
}

#[test]
fn a_model_the_listing_says_writes_no_text_is_not_offered() {
    let src = source(AiProvider::OpenaiCompatible, None, "talker");
    let model = |id: &str, chat| ListedModel {
        id: id.to_owned(),
        chat,
        ..ListedModel::default()
    };
    let list = models(
        &src,
        Listing::Listed(vec![
            model("talker", None),
            model("painter", Some(false)),
            model("image-only-by-name", None),
        ]),
    );
    let names = values(&list);
    assert!(names.contains(&"talker") && names.contains(&"image-only-by-name"));
    assert!(!names.contains(&"painter"), "{names:?}");
}
