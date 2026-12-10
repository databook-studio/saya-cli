//! "Use a local model": offered on request, and choosing one is the typed
//! answers, nothing more.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::draft::ProviderDraft;
use super::prompt::Prompter;
use super::prompt_local::{Discover, offer_local};
use super::prompt_provider::{collect_provider, collect_provider_for};
use crate::local_models::{DATA_SHARING_NOTE, Found, LocalModel, Runtime, ToolSupport};

fn found(runtime: Runtime, base_url: &str, models: &[(&str, ToolSupport)]) -> Found {
    Found {
        runtime,
        base_url: base_url.to_owned(),
        models: models
            .iter()
            .map(|(id, tools)| LocalModel {
                id: (*id).to_owned(),
                tools: *tools,
            })
            .collect(),
        truncated: false,
    }
}

/// A discovery that counts its calls and answers with `result`.
fn counting(result: Vec<Found>) -> (Discover, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let discover: Discover = Arc::new(move || {
        seen.fetch_add(1, Ordering::SeqCst);
        result.clone()
    });
    (discover, calls)
}

fn offer(discover: &Discover, script: &str) -> (Option<ProviderDraft>, String) {
    let mut input = Cursor::new(script.to_owned());
    let mut output = Vec::new();
    let mut prompter = Prompter::new(&mut input, &mut output);
    let choice = offer_local(discover, &mut prompter).ok().flatten();
    (choice.map(|c| c.draft), String::from_utf8(output).unwrap())
}

fn typed(script: &str) -> ProviderDraft {
    let mut input = Cursor::new(script.to_owned());
    let mut output = Vec::new();
    let mut prompter = Prompter::new(&mut input, &mut output);
    collect_provider(&mut prompter)
        .ok()
        .flatten()
        .expect("typed answers")
        .draft
}

/// Runs the provider menu with discovery wired in; returns the draft (if
/// any), the output and the discovery call count.
fn menu(script: &str, found: Vec<Found>) -> (Option<ProviderDraft>, String, usize) {
    let (discover, calls) = counting(found);
    let mut input = Cursor::new(script.to_owned());
    let mut output = Vec::new();
    let mut prompter = Prompter::new(&mut input, &mut output);
    let choice = collect_provider_for(&mut prompter, Some(&discover), None)
        .ok()
        .flatten();
    let out = String::from_utf8(output).unwrap();
    (choice.map(|c| c.draft), out, calls.load(Ordering::SeqCst))
}

#[test]
fn the_local_entry_follows_skip_so_every_number_stays_put() {
    let (_, out, calls) = menu("17\n", vec![]);
    assert!(
        out.contains("  17) skip\n  18) use a local model\n"),
        "{out}"
    );
    assert_eq!(calls, 0, "a menu that is not asked to look never looks");
}

#[test]
fn without_a_discovery_the_menu_has_no_local_entry() {
    let mut input = Cursor::new("17\n");
    let mut output = Vec::new();
    let mut prompter = Prompter::new(&mut input, &mut output);
    let _ = collect_provider(&mut prompter);
    assert!(!String::from_utf8(output).unwrap().contains("local model"));
}

#[test]
fn typing_a_provider_never_looks() {
    let (draft, _, calls) = menu("1\n\n\n", vec![]);
    assert!(draft.is_some());
    assert_eq!(calls, 0);
}

#[test]
fn choosing_the_local_entry_looks_once_and_returns_to_the_menu_when_nothing_is_found() {
    let (draft, out, calls) = menu("18\n17\n", vec![]);
    assert!(draft.is_none());
    assert_eq!(calls, 1);
    assert!(out.contains("No local model runtime answered"), "{out}");
}

#[test]
fn choosing_a_discovered_model_through_the_menu_is_the_typed_config() {
    let runtimes = vec![found(
        Runtime::Ollama,
        "http://127.0.0.1:11434",
        &[("qwen3:8b", ToolSupport::Yes)],
    )];
    let (draft, _, calls) = menu("18\n1\n", runtimes);
    assert_eq!(calls, 1);
    assert_eq!(
        draft.unwrap(),
        typed("1\nqwen3:8b\nhttp://127.0.0.1:11434\n")
    );
}

#[test]
fn nothing_found_says_so_and_falls_back_to_the_ordinary_questions() {
    let (discover, calls) = counting(vec![]);
    let (draft, out) = offer(&discover, "");
    assert!(draft.is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(out.contains("No local model runtime answered"), "{out}");
}

#[test]
fn a_chosen_ollama_model_is_the_typed_ollama_config() {
    let runtimes = vec![found(
        Runtime::Ollama,
        "http://127.0.0.1:11434",
        &[("qwen3:8b", ToolSupport::Yes)],
    )];
    let (discover, _) = counting(runtimes);
    let (draft, out) = offer(&discover, "1\n");
    assert_eq!(
        draft.expect("a draft"),
        typed("1\nqwen3:8b\nhttp://127.0.0.1:11434\n")
    );
    assert!(out.contains("Ollama · qwen3:8b (tools)"), "{out}");
    assert!(
        !out.contains(DATA_SHARING_NOTE),
        "Ollama on loopback is already local: {out}"
    );
}

#[test]
fn a_chosen_openai_compatible_runtime_is_the_typed_config_and_states_the_data_rule() {
    let runtimes = vec![found(
        Runtime::LmStudio,
        "http://127.0.0.1:1234/v1",
        &[("qwen-chat", ToolSupport::Unknown)],
    )];
    let (discover, _) = counting(runtimes);
    let (draft, out) = offer(&discover, "1\n");
    assert_eq!(
        draft.expect("a draft"),
        typed("3\nqwen-chat\nhttp://127.0.0.1:1234/v1\n\n")
    );
    assert!(out.contains(DATA_SHARING_NOTE), "{out}");
    assert!(out.contains("tool calls not confirmed"), "{out}");
}

#[test]
fn a_model_that_cannot_call_tools_is_warned_about_when_chosen() {
    let runtimes = vec![found(
        Runtime::Ollama,
        "http://127.0.0.1:11434",
        &[("gemma:2b", ToolSupport::No)],
    )];
    let (discover, _) = counting(runtimes);
    let (draft, out) = offer(&discover, "1\n");
    assert!(draft.is_some());
    assert!(
        out.contains("warning: gemma:2b reports that it cannot call tools"),
        "{out}"
    );
}

#[test]
fn none_of_these_falls_back_to_the_ordinary_questions() {
    let runtimes = vec![found(
        Runtime::Vllm,
        "http://127.0.0.1:8000/v1",
        &[("m", ToolSupport::Unknown)],
    )];
    let (discover, _) = counting(runtimes);
    let (draft, _) = offer(&discover, "2\n");
    assert!(draft.is_none());
}
