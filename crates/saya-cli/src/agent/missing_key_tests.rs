use std::collections::BTreeMap;

use saya_config::{
    ConfigFile, ConnectionsFile, MapSecretResolver, ResolutionInput, ResolvedAi, SecretRef, resolve,
};

use super::unavailable;

fn base(config: &str) -> ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(config).expect("fixture parses"));
    resolve(input).expect("fixture resolves").ai
}

fn groq(api_key: Option<SecretRef>) -> ResolvedAi {
    ResolvedAi {
        api_key,
        ..base("[ai]\nprovider = \"groq\"\n")
    }
}

fn env(name: &str) -> Option<SecretRef> {
    Some(SecretRef::Env { env: name.into() })
}

#[test]
fn a_missing_env_key_names_the_variable_and_the_command() {
    let resolver = MapSecretResolver::new(BTreeMap::new());
    assert_eq!(
        unavailable(&groq(env("GROQ_API_KEY")), &resolver).as_deref(),
        Some("no API key for groq: set GROQ_API_KEY (or saya config key set groq)")
    );
}

#[test]
fn a_key_that_resolves_or_is_not_needed_says_nothing() {
    let set = MapSecretResolver::new([("GROQ_API_KEY".to_owned(), "gsk-never-printed".to_owned())]);
    assert_eq!(unavailable(&groq(env("GROQ_API_KEY")), &set), None);
    assert_eq!(unavailable(&groq(None), &set), None);
}

#[test]
fn the_words_never_carry_a_key_value() {
    let resolver = MapSecretResolver::new([("OTHER".to_owned(), "gsk-never-printed".to_owned())]);
    let words = unavailable(&groq(env("GROQ_API_KEY")), &resolver).expect("missing");
    assert!(!words.contains("gsk-never-printed"), "{words}");
}

#[test]
fn a_plain_protocol_is_named_by_its_protocol() {
    let ai = ResolvedAi {
        api_key: env("OPENAI_API_KEY"),
        ..base("[ai]\nprovider = \"openai\"\n")
    };
    let words = unavailable(&ai, &MapSecretResolver::new(BTreeMap::new())).expect("missing");
    assert!(
        words.starts_with("no API key for openai: set OPENAI_API_KEY"),
        "{words}"
    );
}
