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
    let Ok(Some(draft)) = collect_provider(&mut prompter) else {
        panic!("provider {number} was not collected");
    };
    (draft.model, String::from_utf8(output).unwrap())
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
