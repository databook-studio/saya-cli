use super::*;

fn resolved(toml: &str) -> Result<saya_config::ResolvedConfig, ConfigError> {
    let config = ConfigFile::from_toml(toml).expect("the file parses");
    resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(config))
}

/// Unset, the stall window is the provider's own two minutes; set, it is the
/// stated value and the doctor view reports it.
#[test]
fn the_stall_window_defaults_to_two_minutes_and_is_configurable() {
    let defaults = resolved("").unwrap();
    assert_eq!(defaults.ai.stall_timeout_seconds, 120);
    assert_eq!(defaults.redacted_diagnostics().stall_timeout_seconds, 120);

    let set = resolved("[ai]\nstall_timeout_seconds = 300\n").unwrap();
    assert_eq!(set.ai.stall_timeout_seconds, 300);
    assert_eq!(set.redacted_diagnostics().stall_timeout_seconds, 300);
}

/// The provider's accepted window is 30..=600 s; the key refuses outside it
/// rather than failing later when the provider is built.
#[test]
fn the_stall_window_is_bounded_to_the_providers_range() {
    for value in [30, 600] {
        assert!(
            resolved(&format!("[ai]\nstall_timeout_seconds = {value}\n")).is_ok(),
            "{value} is inside the bound"
        );
    }
    for value in [0, 29, 601] {
        let error = resolved(&format!("[ai]\nstall_timeout_seconds = {value}\n"))
            .expect_err("a value outside 30..=600 is refused");
        assert!(
            matches!(
                error,
                ConfigError::SettingOutOfRange {
                    field: "stall_timeout_seconds",
                    min: 30,
                    max: 600,
                    ..
                }
            ),
            "{value}: {error:?}"
        );
    }
}
