//! `SAYA_API_KEY` outranks the key variable a provider preset names. The
//! precedence is documented and unchanged; `shadowed_preset_key` lets
//! diagnostics say when it hides a second key. It names variables only.

use std::collections::BTreeMap;

use saya_config::{
    ConfigFile, ConnectionsFile, ResolutionInput, ResolvedAi, resolve, shadowed_preset_key,
};

fn ai(provider: &str, env: &[(&str, &str)]) -> (ResolvedAi, BTreeMap<String, String>) {
    let map: BTreeMap<String, String> = env
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    let file = ConfigFile::from_toml(&format!("[ai]\nprovider = \"{provider}\"\n")).unwrap();
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(file)
        .with_process_env(map.clone());
    (resolve(input).unwrap().ai, map)
}

#[test]
fn both_keys_set_names_the_preset_variable() {
    let (ai, env) = ai(
        "openrouter",
        &[("SAYA_API_KEY", "a"), ("OPENROUTER_API_KEY", "b")],
    );
    assert_eq!(shadowed_preset_key(&ai, &env), Some("OPENROUTER_API_KEY"));
}

#[test]
fn only_one_key_or_an_empty_preset_key_is_silent() {
    let (ai1, env1) = ai("openrouter", &[("SAYA_API_KEY", "a")]);
    assert_eq!(shadowed_preset_key(&ai1, &env1), None);
    let (ai2, env2) = ai("openrouter", &[("OPENROUTER_API_KEY", "b")]);
    assert_eq!(shadowed_preset_key(&ai2, &env2), None);
    let (ai3, env3) = ai(
        "openrouter",
        &[("SAYA_API_KEY", "a"), ("OPENROUTER_API_KEY", "")],
    );
    assert_eq!(shadowed_preset_key(&ai3, &env3), None);
}

#[test]
fn a_plain_protocol_has_no_preset_variable_to_hide() {
    let (ai, env) = ai(
        "openai_compatible",
        &[("SAYA_API_KEY", "a"), ("OPENAI_API_KEY", "b")],
    );
    assert_eq!(shadowed_preset_key(&ai, &env), None);
}
