//! "Use a local model": asked for before the provider questions, answered from
//! what discovery found on loopback, and turned into the same draft the typed
//! answers would have produced.

use saya_config::AiProvider;

use super::draft::ProviderDraft;
use super::prompt::{Cancel, Prompter};
use super::prompt_provider::ProviderChoice;
use crate::local_models::{DATA_SHARING_NOTE, Found, LocalModel, ToolSupport, tool_note};

/// Looks for local runtimes. Injected so tests never touch a real port.
pub(crate) type Discover = std::sync::Arc<dyn Fn() -> Vec<Found> + Send + Sync>;

/// Offers a discovered local model. `Ok(None)` means the user declined, found
/// nothing, or chose none of them, and the ordinary questions follow.
pub(crate) fn offer_local(
    discover: Option<&Discover>,
    prompter: &mut Prompter<'_>,
) -> Result<Option<ProviderChoice>, Cancel> {
    let Some(discover) = discover else {
        return Ok(None);
    };
    let prompt = "Use a local model? Look for Ollama, LM Studio, llama.cpp and vLLM on this \
                  machine (loopback only) [y/N] ";
    if !prompter.confirm(prompt, false)? {
        return Ok(None);
    }
    let found = discover();
    let rows: Vec<(&Found, &LocalModel)> = found
        .iter()
        .flat_map(|runtime| runtime.models.iter().map(move |model| (runtime, model)))
        .collect();
    if rows.is_empty() {
        prompter
            .say("No local model runtime answered on this machine.")
            .map_err(|_| Cancel)?;
        return Ok(None);
    }
    let mut labels: Vec<String> = rows
        .iter()
        .map(|(runtime, model)| label(runtime, model))
        .collect();
    labels.push("none of these".to_owned());
    let names: Vec<&str> = labels.iter().map(String::as_str).collect();
    let choice = prompter.menu("Local models found:", &names, Some(rows.len()))?;
    let Some((runtime, model)) = rows.get(choice) else {
        return Ok(None);
    };
    if let Some(note) = tool_note(model) {
        prompter.say(&note).map_err(|_| Cancel)?;
    }
    if !runtime.runtime.is_ollama() {
        prompter.say(DATA_SHARING_NOTE).map_err(|_| Cancel)?;
    }
    let protocol = if runtime.runtime.is_ollama() {
        AiProvider::Ollama
    } else {
        AiProvider::OpenaiCompatible
    };
    Ok(Some(ProviderChoice {
        draft: ProviderDraft {
            provider: protocol.into(),
            model: model.id.clone(),
            base_url: Some(runtime.base_url.clone()),
            api_key_env: None,
            api_key_keyring: None,
        },
        key: None,
    }))
}

fn label(runtime: &Found, model: &LocalModel) -> String {
    let tools = match model.tools {
        ToolSupport::Yes => "tools",
        ToolSupport::No => "no tool calls",
        ToolSupport::Unknown => "tool calls not confirmed",
    };
    format!("{} · {} ({tools})", runtime.runtime.display(), model.id)
}
