//! The provider questions: provider, model (default
//! shown, editable), base URL where the provider needs one, and — for
//! anything but ollama — an environment-variable NAME for the API key. The
//! answer `keyring` instead reads the key itself with echo off and keeps it
//! only until the write is confirmed; the config gets the entry name, never
//! the value. An environment variable's value is never asked for or echoed;
//! only its presence is reported.

use saya_config::{AiProvider, PRESETS, ProviderName, default_model};

use super::draft::ProviderDraft;
use super::pending_key::PendingKey;
use super::prompt::{Cancel, Prompter, env_field, text_field};
use super::prompt_local::{Discover, offer_local};

/// The menu entry that looks for local runtimes (after `skip`).
const LOCAL_CHOICE: &str = "use a local model";

/// What the provider questions produced: the draft (names only) and, when the
/// user chose the OS keyring, the key to store once the write is confirmed.
pub(crate) struct ProviderChoice {
    pub(crate) draft: ProviderDraft,
    pub(crate) key: Option<PendingKey>,
}

/// Where the key comes from, as answered at the key question.
enum KeySource {
    Env(Option<String>),
    Keyring,
}

/// `keyring` (any case) chooses the OS keyring; an environment-variable name
/// is upper case, so the two cannot collide. Anything else is an env answer.
fn key_source_field(
    line: &str,
    suggested: Option<&str>,
    accept_suggested: bool,
) -> Result<KeySource, String> {
    if line.trim().eq_ignore_ascii_case("keyring") {
        return Ok(KeySource::Keyring);
    }
    env_field(line, suggested, accept_suggested).map(KeySource::Env)
}

const KEYRING_TIP: &str = "Tip: answer `keyring` to type the key now and store it in the OS \
                           keyring instead of using an environment variable.";

/// What a provider asks beyond its model: ollama is local (default base URL,
/// no key); cloud providers carry a suggested key variable; an
/// openai_compatible endpoint must state its base URL.
#[derive(Clone, Copy)]
enum ProviderAsk {
    Local(&'static str),
    Cloud(&'static str),
    Compatible,
}

/// The five protocol choices keep their numbers; every other preset follows,
/// each asking for the key variable the preset names. The presets come from
/// the one table in `saya-config`, so the prompt cannot drift from resolution.
fn provider_choices() -> Vec<(ProviderName, ProviderAsk)> {
    let mut choices = vec![
        (
            AiProvider::Ollama.into(),
            ProviderAsk::Local("http://localhost:11434"),
        ),
        (
            AiProvider::Openai.into(),
            ProviderAsk::Cloud("OPENAI_API_KEY"),
        ),
        (AiProvider::OpenaiCompatible.into(), ProviderAsk::Compatible),
        (
            AiProvider::Anthropic.into(),
            ProviderAsk::Cloud("ANTHROPIC_API_KEY"),
        ),
        (
            AiProvider::Gemini.into(),
            ProviderAsk::Cloud("GEMINI_API_KEY"),
        ),
    ];
    // A cloud route needs `[ai.cloud]` settings the questions cannot ask for.
    choices.extend(
        PRESETS
            .iter()
            .filter(|row| row.cloud.is_none())
            .filter_map(|row| {
                let name = ProviderName::parse(row.name)?;
                name.preset()
                    .map(|_| (name, ProviderAsk::Cloud(row.key_env)))
            }),
    );
    choices
}

#[cfg(test)]
pub(crate) fn collect_provider(
    prompter: &mut Prompter<'_>,
) -> Result<Option<ProviderChoice>, Cancel> {
    collect_provider_with(prompter, None)
}

/// The provider questions, with "use a local model" appended after `skip` when
/// a discovery is given, so every existing choice keeps its number. Choosing it
/// is the request to look; a search that offers nothing returns to the menu.
pub(crate) fn collect_provider_with(
    prompter: &mut Prompter<'_>,
    local: Option<&Discover>,
) -> Result<Option<ProviderChoice>, Cancel> {
    let choices = provider_choices();
    let mut names: Vec<&str> = choices.iter().map(|(p, _)| p.as_str()).collect();
    names.push("skip");
    if local.is_some() {
        names.push(LOCAL_CHOICE);
    }
    let choice = loop {
        let choice = prompter.menu("Choose an AI provider:", &names, Some(0))?;
        if choice != choices.len() + 1 {
            break choice;
        }
        if let Some(found) = local.and_then(|discover| offer_local(discover, prompter).transpose())
        {
            return found.map(Some);
        }
    };
    if choice == choices.len() {
        return Ok(None); // skip
    }
    let (provider, ask) = choices[choice];
    let default_model = provider
        .preset()
        .map_or_else(|| default_model(provider.protocol()), |row| row.model);
    let model = prompter.ask(&format!("Model [{default_model}]: "), |line| {
        text_field(line, Some(default_model))
    })?;
    let (base_url, source) = match ask {
        ProviderAsk::Local(url) => {
            let base_url = prompter.ask(&format!("Base URL [{url}]: "), |line| {
                text_field(line, Some(url))
            })?;
            (Some(base_url), KeySource::Env(None))
        }
        ProviderAsk::Cloud(suggested) => {
            prompter.say(KEYRING_TIP).map_err(|_| Cancel)?;
            let prompt =
                format!("API key environment variable name [{suggested}] (never the key itself): ");
            let source = prompter.ask(&prompt, |line| {
                key_source_field(line, Some(suggested), true)
            })?;
            (None, source)
        }
        ProviderAsk::Compatible => {
            let base_url = prompter.ask("Base URL: ", |line| text_field(line, None))?;
            prompter.say(KEYRING_TIP).map_err(|_| Cancel)?;
            let prompt =
                "API key environment variable name (blank to skip; never the key itself): ";
            let source = prompter.ask(prompt, |line| key_source_field(line, None, false))?;
            (Some(base_url), source)
        }
    };
    let (api_key_env, api_key_keyring, key) = match source {
        KeySource::Env(env) => (env, None, None),
        KeySource::Keyring => {
            let pending = collect_keyring_key(prompter, provider.as_str())?;
            (None, Some(pending.name().to_owned()), Some(pending))
        }
    };
    if let Some(env) = &api_key_env {
        let state = if std::env::var_os(env).is_some() {
            "is currently set"
        } else {
            "is not set"
        };
        prompter
            .say(&format!("{env} {state}."))
            .map_err(|_| Cancel)?;
    }
    Ok(Some(ProviderChoice {
        draft: ProviderDraft {
            provider,
            model,
            base_url,
            api_key_env,
            api_key_keyring,
        },
        key,
    }))
}

/// The entry name, then the key itself (hidden). Nothing is stored here; the
/// flow stores the key after the write is confirmed.
fn collect_keyring_key(
    prompter: &mut Prompter<'_>,
    default_name: &str,
) -> Result<PendingKey, Cancel> {
    let name = prompter.ask(&format!("Keyring entry name [{default_name}]: "), |line| {
        let name = text_field(line, Some(default_name))?;
        saya_config::validate_new_key_name(&name)
            .map(|()| name)
            .map_err(|_| "use letters, digits, '_', '.' or '-' (1 to 64 characters)".to_owned())
    })?;
    let value = prompter.secret("API key (typed hidden; stored only in the OS keyring): ")?;
    prompter
        .say(&format!(
            "The key will be stored in the OS keyring as \"{name}\" once you confirm; \
             the config gets only that name."
        ))
        .map_err(|_| Cancel)?;
    Ok(PendingKey::new(name, value))
}
