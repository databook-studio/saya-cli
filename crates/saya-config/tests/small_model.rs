//! `[ai] small_model` — the cheaper model for side requests and named helpers.
//!
//! Unset it is nothing: every side request and helper keeps the main model.

use saya_config::{
    ConfigError, ConfigFile, ConnectionsFile, MAX_ENDPOINT_STRING_CHARS, ResolutionInput,
    ResolvedConfig, resolve,
};

fn resolved(toml: &str) -> Result<ResolvedConfig, ConfigError> {
    let config = ConfigFile::from_toml(toml).expect("the config parses");
    resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(config))
}

#[test]
fn unset_small_model_leaves_every_side_request_on_the_main_model() {
    let config = resolved("[ai]\nmodel = 'big'\n").unwrap();
    assert_eq!(config.ai.small_model, None);
    assert_eq!(config.ai.side_model(), "big");
    assert_eq!(config.ai.helper_model(None), None);
    assert_eq!(config.ai.helper_model(Some("small")), None);
    assert_eq!(config.ai.helper_model(Some("other")), Some("other".into()));
}

#[test]
fn a_declared_small_model_is_what_side_work_and_small_helpers_use() {
    let config = resolved("[ai]\nmodel = 'big'\nsmall_model = 'tiny'\n").unwrap();
    assert_eq!(config.ai.small_model.as_deref(), Some("tiny"));
    assert_eq!(config.ai.side_model(), "tiny");
    assert_eq!(config.ai.helper_model(Some("small")), Some("tiny".into()));
    assert_eq!(config.ai.helper_model(None), None, "no model keeps main");
    assert_eq!(config.ai.helper_model(Some("x")), Some("x".into()));
    assert_eq!(config.ai.model, "big", "the main model is untouched");
}

#[test]
fn small_model_is_bounded_and_never_empty() {
    let long = "m".repeat(MAX_ENDPOINT_STRING_CHARS + 1);
    let error = resolved(&format!("[ai]\nsmall_model = '{long}'\n")).unwrap_err();
    assert!(matches!(
        error,
        ConfigError::EndpointStringTooLong {
            field: "ai.small_model",
            ..
        }
    ));
    let error = resolved("[ai]\nsmall_model = ' '\n").unwrap_err();
    assert!(matches!(
        error,
        ConfigError::EmptySetting {
            field: "ai.small_model"
        }
    ));
}

#[test]
fn small_model_follows_layer_precedence_and_is_recorded() {
    let user = ConfigFile::from_toml("[ai]\nsmall_model = 'user'\n").unwrap();
    let project = ConfigFile::from_toml("[ai]\nsmall_model = 'project'\n").unwrap();
    let config = resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(user)
            .with_project(project),
    )
    .unwrap();
    assert_eq!(config.ai.small_model.as_deref(), Some("project"));
    assert!(config.provenance.get("ai.small_model").is_some());
}
