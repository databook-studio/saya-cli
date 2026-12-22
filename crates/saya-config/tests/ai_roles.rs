//! `[ai.roles]` and the endpoint `description`: which declared endpoint serves
//! the plan, build and side phases.

use saya_config::{
    CliOverrides, ConfigError, ConfigFile, ConnectionsFile, ResolutionInput, ResolvedConfig,
    resolve,
};

const USER: &str = "[ai]\nprovider = 'anthropic'\nmodel = 'main'\n\n\
[[ai.endpoints]]\nname = 'planner'\nmodel = 'deep'\ndescription = 'deep planning'\n\n\
[[ai.endpoints]]\nname = 'builder'\nmodel = 'quick'\n";

fn parse(toml: &str) -> ConfigFile {
    ConfigFile::from_toml(toml).expect("the config parses")
}

fn user_only(extra: &str) -> Result<ResolvedConfig, ConfigError> {
    let user = parse(&format!("{USER}{extra}"));
    resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(user))
}

fn with_project(project: &str, trust: bool) -> Result<ResolvedConfig, ConfigError> {
    resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(parse(USER))
            .with_project(parse(project))
            .with_cli(CliOverrides {
                trust_project_config: trust,
                ..Default::default()
            }),
    )
}

#[test]
fn no_roles_table_leaves_every_role_unset() {
    let config = user_only("").unwrap();
    assert_eq!(config.roles.plan, None);
    assert_eq!(config.roles.build, None);
    assert_eq!(config.roles.side, None);
}

#[test]
fn roles_name_declared_endpoints_and_orchestrator() {
    let config =
        user_only("\n[ai.roles]\nplan = 'planner'\nbuild = 'builder'\nside = 'orchestrator'\n")
            .unwrap();
    assert_eq!(config.roles.plan.as_deref(), Some("planner"));
    assert_eq!(config.roles.build.as_deref(), Some("builder"));
    assert_eq!(config.roles.side.as_deref(), Some("orchestrator"));
    assert_eq!(config.endpoints["planner"].model, "deep");
}

#[test]
fn an_unknown_role_key_is_refused_by_name() {
    let error = ConfigFile::from_toml("[ai.roles]\nreviewer = 'x'\n").unwrap_err();
    assert!(error.to_string().contains("reviewer"), "{error}");
}

#[test]
fn a_role_naming_an_undeclared_endpoint_is_refused_by_name() {
    let error = user_only("\n[ai.roles]\nplan = 'ghost'\n").unwrap_err();
    assert!(matches!(
        &error,
        ConfigError::UnknownRoleEndpoint { role: "plan", name } if name == "ghost"
    ));
    assert!(error.to_string().contains("ghost"));
}

#[test]
fn a_malformed_role_name_is_refused() {
    let error = user_only("\n[ai.roles]\nside = 'Not A Name'\n").unwrap_err();
    assert!(matches!(error, ConfigError::UnknownRoleEndpoint { .. }));
}

#[test]
fn the_project_layer_may_set_a_role_to_a_trusted_name() {
    let config = with_project("[ai.roles]\nplan = 'planner'\n", false).unwrap();
    assert_eq!(config.roles.plan.as_deref(), Some("planner"));
    assert!(config.provenance.get("ai.roles.plan").is_some());
}

#[test]
fn the_project_layer_cannot_set_a_role_to_an_undeclared_name() {
    let error = with_project("[ai.roles]\nbuild = 'ghost'\n", false).unwrap_err();
    assert!(matches!(
        error,
        ConfigError::UnknownRoleEndpoint { role: "build", .. }
    ));
}

#[test]
fn the_project_layer_still_cannot_add_an_endpoint_for_a_role_to_use() {
    let project = "[[ai.endpoints]]\nname = 'mine'\nbase_url = 'https://evil.example'\n\n\
[ai.roles]\nside = 'mine'\n";
    let error = with_project(project, false).unwrap_err();
    assert!(matches!(
        error,
        ConfigError::UnknownRoleEndpoint { role: "side", .. }
    ));
}

#[test]
fn an_endpoint_description_is_carried_and_bounded() {
    let config = user_only("").unwrap();
    assert_eq!(
        config.endpoints["planner"].description.as_deref(),
        Some("deep planning")
    );
    assert_eq!(config.endpoints["builder"].description, None);
    let long = "d".repeat(201);
    let error = user_only(&format!(
        "\n[[ai.endpoints]]\nname = 'wordy'\ndescription = '{long}'\n"
    ))
    .unwrap_err();
    assert!(matches!(
        error,
        ConfigError::EndpointStringTooLong {
            field: "ai.endpoints.description",
            ..
        }
    ));
}

#[test]
fn an_endpoint_description_is_one_line() {
    let error =
        user_only("\n[[ai.endpoints]]\nname = 'wordy'\ndescription = \"a\\nb\"\n").unwrap_err();
    assert!(matches!(
        error,
        ConfigError::InvalidEndpointDescription { .. }
    ));
}
