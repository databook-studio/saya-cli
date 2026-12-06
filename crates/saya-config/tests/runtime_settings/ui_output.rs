use super::*;

/// The `[ui] theme` setting resolves from the config file, and a config that
/// sets nothing keeps `auto` — the default a user who never touches the
/// setting gets.
#[test]
fn ui_theme_resolves_from_file_with_auto_default() {
    let config = ConfigFile::from_toml("[ui]\ntheme = 'light'\n").unwrap();
    let resolved = saya_config::resolve(
        saya_config::ResolutionInput::new(ConnectionsFile::default()).with_user(config),
    )
    .unwrap();
    assert_eq!(resolved.ui_theme, ThemeChoice::Light);

    let defaults =
        saya_config::resolve(saya_config::ResolutionInput::new(ConnectionsFile::default()))
            .unwrap();
    assert_eq!(defaults.ui_theme, ThemeChoice::Auto);
}

/// The `[ui] notifications` switch is on by default, and a file can turn it
/// off; the threshold defaults to thirty seconds and a file can move it.
#[test]
fn notification_settings_resolve_with_their_documented_defaults() {
    let defaults =
        saya_config::resolve(saya_config::ResolutionInput::new(ConnectionsFile::default()))
            .unwrap();
    assert!(defaults.ui_notifications, "notifications are on by default");
    assert_eq!(defaults.ui_notify_after_seconds, 30);

    let config =
        ConfigFile::from_toml("[ui]\nnotifications = false\nnotify_after_seconds = 5\n").unwrap();
    let resolved = saya_config::resolve(
        saya_config::ResolutionInput::new(ConnectionsFile::default()).with_user(config),
    )
    .unwrap();
    assert!(!resolved.ui_notifications, "the switch turns them off");
    assert_eq!(resolved.ui_notify_after_seconds, 5);
}

/// The `--theme` CLI override has the highest precedence, so a flag wins over
/// a `[ui] theme` value the config file declared.
#[test]
fn cli_theme_flag_overrides_the_config_file_value() {
    let config = ConfigFile::from_toml("[ui]\ntheme = 'light'\n").unwrap();
    let resolved = saya_config::resolve(
        saya_config::ResolutionInput::new(ConnectionsFile::default())
            .with_user(config)
            .with_cli(saya_config::CliOverrides {
                theme: Some(ThemeChoice::Dark),
                ..Default::default()
            }),
    )
    .unwrap();
    assert_eq!(resolved.ui_theme, ThemeChoice::Dark);
}

/// The `--no-color` CLI override resolves through the ordinary layer chain:
/// the effective value becomes `Never` and the provenance names the flag, so
/// `config show --explain` attributes `output.color` to the command line
/// instead of the resolver's value being mutated after the fact.
#[test]
fn cli_no_color_flag_resolves_never_and_names_its_source() {
    let config = ConfigFile::from_toml("[output]\ncolor = 'always'\n").unwrap();
    let resolved = saya_config::resolve(
        saya_config::ResolutionInput::new(ConnectionsFile::default())
            .with_user(config)
            .with_cli(saya_config::CliOverrides {
                color: Some(ColorChoice::Never),
                ..Default::default()
            }),
    )
    .unwrap();
    assert_eq!(resolved.output_color, ColorChoice::Never);
    let origin = resolved.provenance.get("output.color").unwrap();
    assert_eq!(
        origin.source,
        SettingSource::Cli {
            flag: "--no-color".into()
        }
    );
}

/// Without the override the existing policy holds untouched: a config file's
/// `[output] color` wins with its file attribution, and with nothing anywhere
/// the built-in default `auto` holds with default provenance.
#[test]
fn without_the_color_override_the_existing_policy_holds() {
    let resolved = resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml("[output]\ncolor = 'always'\n").unwrap()),
    )
    .unwrap();
    assert_eq!(resolved.output_color, ColorChoice::Always);
    let origin = resolved.provenance.get("output.color").unwrap();
    assert_eq!(origin.source, SettingSource::UserFile);

    let resolved = resolve(ResolutionInput::new(ConnectionsFile::default())).unwrap();
    assert_eq!(resolved.output_color, ColorChoice::Auto);
    let origin = resolved.provenance.get("output.color").unwrap();
    assert_eq!(origin.source, SettingSource::Default);
}

/// The `[ui] update_check` switch is on by default and a file can turn it off.
#[test]
fn update_check_setting_resolves_with_its_documented_default() {
    let defaults =
        saya_config::resolve(saya_config::ResolutionInput::new(ConnectionsFile::default()))
            .unwrap();
    assert!(defaults.ui_update_check, "the check is on by default");

    let config = ConfigFile::from_toml("[ui]\nupdate_check = false\n").unwrap();
    let resolved = saya_config::resolve(
        saya_config::ResolutionInput::new(ConnectionsFile::default()).with_user(config),
    )
    .unwrap();
    assert!(!resolved.ui_update_check, "the switch turns the check off");
}

/// The `[ui] status_cost` switch is on by default and a file can turn it off.
#[test]
fn status_cost_setting_resolves_with_its_documented_default() {
    let defaults =
        saya_config::resolve(saya_config::ResolutionInput::new(ConnectionsFile::default()))
            .unwrap();
    assert!(defaults.ui_status_cost, "the segment is on by default");

    let config = ConfigFile::from_toml("[ui]\nstatus_cost = false\n").unwrap();
    let resolved = saya_config::resolve(
        saya_config::ResolutionInput::new(ConnectionsFile::default()).with_user(config),
    )
    .unwrap();
    assert!(!resolved.ui_status_cost, "the switch hides the segment");
    let origin = resolved.provenance.get("ui.status_cost").unwrap();
    assert_eq!(origin.source, SettingSource::UserFile);
}
