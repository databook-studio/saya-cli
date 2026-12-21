use super::*;
use saya_config::SettingSource;

const KEY: &str = "[permissions]\nallow_bypass_in_editors = true\n";

fn user_with(toml: &str) -> ResolutionInput {
    ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(toml).expect("user fixture must parse"))
}

/// A repository cannot make editors offer `bypass`: the table is protected
/// whole, and the refusal is reported.
#[test]
fn project_layer_cannot_allow_bypass_in_editors() {
    let resolved = resolve(project_with(KEY)).expect("resolution succeeds");
    assert!(!resolved.permissions.allow_bypass_in_editors);
    assert!(
        resolved
            .ignored_project_overrides
            .iter()
            .any(|name| name == "permissions"),
        "{:?}",
        resolved.ignored_project_overrides
    );
}

/// Even a launch that trusts the project config does not hand it this key:
/// the value is read from the user layer alone.
#[test]
fn trusting_the_project_config_does_not_unlock_it() {
    let input = project_with(KEY).with_cli(CliOverrides {
        trust_project_config: true,
        ..CliOverrides::default()
    });
    let resolved = resolve(input).expect("resolution succeeds");
    assert!(!resolved.permissions.allow_bypass_in_editors);
    assert_ne!(
        resolved
            .provenance
            .get("permissions.allow_bypass_in_editors")
            .map(|origin| &origin.source),
        Some(&SettingSource::ProjectFile)
    );
}

/// Neither the process environment nor an env file can state it.
#[test]
fn the_environment_cannot_allow_bypass_in_editors() {
    for var in [
        "SAYA_ALLOW_BYPASS_IN_EDITORS",
        "SAYA_PERMISSIONS_ALLOW_BYPASS_IN_EDITORS",
    ] {
        let input = ResolutionInput::new(ConnectionsFile::default())
            .with_process_env([(var, "true")])
            .with_env_file([(var, "true")]);
        let resolved = resolve(input).expect("resolution succeeds");
        assert!(!resolved.permissions.allow_bypass_in_editors, "{var}");
    }
}

/// The user layer may state it; absent and `false` are closed, and the key
/// is independent of the terminal's `allow_bypass`.
#[test]
fn user_layer_may_allow_it_and_the_default_is_closed() {
    let resolved = resolve(user_with(KEY)).expect("resolution succeeds");
    assert!(resolved.permissions.allow_bypass_in_editors);
    assert!(!resolved.permissions.allow_bypass, "a separate key");
    assert_eq!(
        resolved
            .provenance
            .get("permissions.allow_bypass_in_editors")
            .map(|origin| &origin.source),
        Some(&SettingSource::UserFile)
    );
    let closed = resolve(user_with("[permissions]\nallow_bypass = true\n")).unwrap();
    assert!(!closed.permissions.allow_bypass_in_editors);
    let off = resolve(user_with(
        "[permissions]\nallow_bypass_in_editors = false\n",
    ))
    .unwrap();
    assert!(!off.permissions.allow_bypass_in_editors);
    let default = resolve(ResolutionInput::new(ConnectionsFile::default())).unwrap();
    assert!(!default.permissions.allow_bypass_in_editors);
    assert_eq!(
        default
            .provenance
            .get("permissions.allow_bypass_in_editors")
            .map(|origin| &origin.source),
        Some(&SettingSource::Default)
    );
}

/// A project layer's attempt to state it after the user did leaves the
/// user's value.
#[test]
fn a_project_withdrawal_does_not_undo_the_users_choice() {
    let input = user_with(KEY).with_project(
        ConfigFile::from_toml("[permissions]\nallow_bypass_in_editors = false\n").unwrap(),
    );
    let resolved = resolve(input).unwrap();
    assert!(resolved.permissions.allow_bypass_in_editors);
}
