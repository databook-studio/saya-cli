use std::collections::BTreeMap;

use saya_config::{ConfigFile, ConnectionsFile, ResolutionInput, resolve};

use super::key_shadow_lines;

fn lines(provider: &str, env: &[(&str, &str)]) -> Vec<String> {
    let map: BTreeMap<String, String> = env
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    let file = ConfigFile::from_toml(&format!("[ai]\nprovider = \"{provider}\"\n")).unwrap();
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(file)
        .with_process_env(map.clone());
    key_shadow_lines(&resolve(input).unwrap().ai, &map)
}

#[test]
fn doctor_warns_once_naming_both_variables_and_never_a_value() {
    let got = lines(
        "openrouter",
        &[
            ("SAYA_API_KEY", "value-one-xyz"),
            ("OPENROUTER_API_KEY", "value-two-xyz"),
        ],
    );
    assert_eq!(got.len(), 1, "{got:?}");
    let line = &got[0];
    assert!(line.contains("SAYA_API_KEY") && line.contains("OPENROUTER_API_KEY"));
    assert!(line.contains("unset SAYA_API_KEY"), "{line}");
    assert!(!line.contains("value-"), "{line}");
}

#[test]
fn doctor_is_silent_without_a_second_key() {
    assert!(lines("openrouter", &[("SAYA_API_KEY", "a")]).is_empty());
}
