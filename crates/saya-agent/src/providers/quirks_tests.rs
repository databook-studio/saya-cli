use super::*;

const OPENROUTER: &str = "https://openrouter.ai/api/v1";
const GATEWAY: &str = "https://gateway.example/v1";

fn resolve(protocol: &str, base_url: Option<&str>, model: &str) -> Quirks {
    Quirks::resolve(protocol, base_url, model)
}

#[test]
fn the_native_openai_route_replays_no_reasoning() {
    assert_eq!(resolve("openai", None, "gpt-5").replay, ReplayShape::None);
}

#[test]
fn an_o_series_model_replays_no_reasoning_on_any_non_openrouter_route() {
    for base in [None, Some(GATEWAY)] {
        assert_eq!(resolve("openai", base, "o3-mini").replay, ReplayShape::None);
        assert_eq!(resolve("openai", base, " O4 ").replay, ReplayShape::None);
    }
}

#[test]
fn a_compatible_route_replays_reasoning_content() {
    assert_eq!(
        resolve("openai", Some(GATEWAY), "deepseek-chat").replay,
        ReplayShape::ReasoningContent
    );
}

#[test]
fn openrouter_takes_its_own_replay_and_effort_shape_even_for_an_o_series_id() {
    for model in ["deepseek/deepseek-chat", "o3-mini"] {
        let quirks = resolve("openai", Some(OPENROUTER), model);
        assert_eq!(quirks.replay, ReplayShape::OpenRouter);
        assert!(quirks.nested_reasoning_effort);
    }
    assert!(!resolve("openai", Some(GATEWAY), "m").nested_reasoning_effort);
}

#[test]
fn anthropic_adaptive_requests_carry_no_temperature_on_every_route() {
    for base in [None, Some(OPENROUTER), Some(GATEWAY)] {
        assert!(resolve("anthropic", base, "m").no_temperature_with_adaptive);
    }
    assert!(!resolve("openai", None, "m").no_temperature_with_adaptive);
}

#[test]
fn only_the_openrouter_anthropic_route_escalates_medium_to_adaptive() {
    assert!(resolve("anthropic", Some(OPENROUTER), "m").adaptive_medium_policy);
    assert!(!resolve("anthropic", None, "m").adaptive_medium_policy);
    assert!(!resolve("anthropic", Some(GATEWAY), "m").adaptive_medium_policy);
}

#[test]
fn attribution_headers_are_allowed_only_for_the_exact_openrouter_host() {
    for protocol in ["openai", "anthropic", "gemini", "ollama"] {
        assert!(resolve(protocol, Some(OPENROUTER), "m").attribution_headers);
        assert!(!resolve(protocol, Some(GATEWAY), "m").attribution_headers);
        assert!(
            !resolve(protocol, Some("https://openrouter.ai.evil.example"), "m").attribution_headers
        );
        assert!(!resolve(protocol, None, "m").attribution_headers);
    }
}

#[test]
fn every_row_has_a_unique_id_a_reason_and_a_summary() {
    let mut ids = std::collections::BTreeSet::new();
    for row in rows::ROWS {
        assert!(ids.insert(row.id), "duplicate quirk id {}", row.id);
        assert!(!row.reason.trim().is_empty(), "{} has no reason", row.id);
        assert!(!row.summary.trim().is_empty(), "{} has no summary", row.id);
        assert!(
            row.reason.len() <= 200 && row.summary.len() <= 100,
            "{}",
            row.id
        );
    }
}

#[test]
fn no_two_rows_share_a_match() {
    let mut seen = Vec::new();
    for row in rows::ROWS {
        let key = (
            row.protocol,
            row.routes,
            match row.model {
                ModelMatch::Any => &[][..],
                ModelMatch::Family(prefixes) => prefixes,
            },
            std::mem::discriminant(&row.behaviour),
        );
        assert!(
            !seen.contains(&key),
            "{} repeats another row's match",
            row.id
        );
        seen.push(key);
    }
}

#[test]
fn replay_rows_never_overlap_on_a_route_and_model() {
    for protocol in ["openai", "anthropic", "gemini", "ollama"] {
        for base in [None, Some(OPENROUTER), Some(GATEWAY)] {
            for model in ["gpt-5", "o3-mini", "deepseek-chat"] {
                let route = Route::of(base);
                let replays = rows::ROWS
                    .iter()
                    .filter(|row| matches!(row.behaviour, Behaviour::Replay(_)))
                    .filter(|row| row.applies(protocol, route, model))
                    .count();
                assert!(
                    replays <= 1,
                    "{protocol} {base:?} {model}: {replays} replay rows"
                );
            }
        }
    }
}

#[test]
fn notes_list_the_applicable_rows_and_are_empty_when_none_apply() {
    assert!(provider_quirk_notes("openai", Some(GATEWAY), "deepseek-chat").is_empty());
    let ids = |notes: Vec<QuirkNote>| notes.into_iter().map(|n| n.id).collect::<Vec<_>>();
    assert_eq!(
        ids(provider_quirk_notes("openai", Some(GATEWAY), "o3-mini")),
        ["openai-o-series-no-reasoning-replay"]
    );
    assert!(provider_quirk_notes("openai", Some(OPENROUTER), "m").len() <= MAX_QUIRK_NOTES);
}

#[test]
fn every_row_is_reachable_by_some_configuration() {
    for row in rows::ROWS {
        let protocol = row.protocol.unwrap_or("openai");
        let routes = if row.routes.is_empty() {
            &[Route::Native, Route::OpenRouter, Route::Compatible][..]
        } else {
            row.routes
        };
        let model = match row.model {
            ModelMatch::Any => "m",
            ModelMatch::Family(prefixes) => prefixes[0],
        };
        assert!(
            routes
                .iter()
                .any(|route| row.applies(protocol, *route, model)),
            "{}",
            row.id
        );
    }
}

const REASONING_MODELS: [&str; 6] = [
    "o1",
    "o3-pro",
    "o4-mini",
    "gpt-5",
    "gpt-5-codex",
    "codex-mini-latest",
];

#[test]
fn responses_reasoning_models_take_no_temperature_and_return_encrypted_reasoning() {
    for model in REASONING_MODELS {
        for base in [None, Some(GATEWAY)] {
            let quirks = resolve("openai_responses", base, model);
            assert!(quirks.no_temperature, "{model}");
            assert!(quirks.encrypted_reasoning, "{model}");
        }
    }
}

#[test]
fn responses_other_models_keep_temperature_and_ask_for_no_reasoning_extras() {
    for model in ["gpt-4.1", "gpt-4o-mini", "deepseek-chat", "test-model"] {
        let quirks = resolve("openai_responses", None, model);
        assert!(!quirks.no_temperature, "{model}");
        assert!(!quirks.encrypted_reasoning, "{model}");
    }
}

#[test]
fn the_responses_rows_never_reach_the_chat_protocol() {
    for model in REASONING_MODELS {
        let quirks = resolve("openai", None, model);
        assert!(
            !quirks.no_temperature && !quirks.encrypted_reasoning,
            "{model}"
        );
    }
}
