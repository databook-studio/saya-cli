//! `[ai.roles]` review, fallback and escalate, plus `[ai.review]` and
//! `[ai.escalation]`: which endpoint reviews, backs up, or takes over.

use saya_config::{
    CliOverrides, ConfigError, ConfigFile, ConnectionsFile, EscalationWhen, ResolutionInput,
    ResolvedConfig, ReviewAuto, resolve,
};

const USER: &str = "[ai]\nprovider = 'anthropic'\nmodel = 'main'\n\n\
[[ai.endpoints]]\nname = 'reviewer'\nmodel = 'r'\n\n\
[[ai.endpoints]]\nname = 'backup'\nmodel = 'b'\n\n\
[[ai.endpoints]]\nname = 'local'\nmodel = 'l'\n\n\
[[ai.endpoints]]\nname = 'strong'\nmodel = 's'\n";

fn parse(toml: &str) -> ConfigFile {
    ConfigFile::from_toml(toml).expect("the config parses")
}

fn user_only(extra: &str) -> Result<ResolvedConfig, ConfigError> {
    let user = parse(&format!("{USER}{extra}"));
    resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(user))
}

fn with_project(project: &str) -> Result<ResolvedConfig, ConfigError> {
    resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(parse(USER))
            .with_project(parse(project))
            .with_cli(CliOverrides::default()),
    )
}

#[test]
fn review_fallback_and_escalate_default_to_unset() {
    let config = user_only("").unwrap();
    assert_eq!(config.roles.review, None);
    assert_eq!(config.roles.escalate, None);
    assert!(config.roles.fallback.is_empty());
    assert_eq!(config.roles.review_auto, ReviewAuto::Off);
    assert_eq!(config.roles.escalation_when, EscalationWhen::Off);
}

#[test]
fn the_new_roles_name_declared_endpoints_and_orchestrator() {
    let config = user_only(
        "\n[ai.roles]\nreview = 'reviewer'\nescalate = 'strong'\n\
fallback = ['backup', 'orchestrator', 'local']\n",
    )
    .unwrap();
    assert_eq!(config.roles.review.as_deref(), Some("reviewer"));
    assert_eq!(config.roles.escalate.as_deref(), Some("strong"));
    assert_eq!(config.roles.fallback, ["backup", "orchestrator", "local"]);
    assert_eq!(config.roles.get("review"), Some("reviewer"));
    assert_eq!(config.roles.get("escalate"), Some("strong"));
}

#[test]
fn escalation_asks_by_default_once_an_escalate_role_is_set() {
    let config = user_only("\n[ai.roles]\nescalate = 'strong'\n").unwrap();
    assert_eq!(config.roles.escalation_when, EscalationWhen::Ask);
}

#[test]
fn escalation_and_review_settings_parse() {
    let config = user_only(
        "\n[ai.roles]\nescalate = 'strong'\n[ai.review]\nauto = 'after_changes'\n\
[ai.escalation]\nwhen = 'auto'\n",
    )
    .unwrap();
    assert_eq!(config.roles.review_auto, ReviewAuto::AfterChanges);
    assert_eq!(config.roles.escalation_when, EscalationWhen::Auto);
    let off =
        user_only("\n[ai.roles]\nescalate = 'strong'\n[ai.escalation]\nwhen = 'off'\n").unwrap();
    assert_eq!(off.roles.escalation_when, EscalationWhen::Off);
}

#[test]
fn an_unknown_review_or_escalation_value_is_refused() {
    assert!(ConfigFile::from_toml("[ai.review]\nauto = 'always'\n").is_err());
    assert!(ConfigFile::from_toml("[ai.escalation]\nwhen = 'sometimes'\n").is_err());
    assert!(ConfigFile::from_toml("[ai.review]\nother = 1\n").is_err());
}

#[test]
fn a_new_role_naming_an_undeclared_endpoint_is_refused_by_name() {
    for (key, role) in [("review", "review"), ("escalate", "escalate")] {
        let error = user_only(&format!("\n[ai.roles]\n{key} = 'ghost'\n")).unwrap_err();
        assert!(
            matches!(&error, ConfigError::UnknownRoleEndpoint { role: r, name } if *r == role && name == "ghost"),
            "{error}"
        );
    }
    let error = user_only("\n[ai.roles]\nfallback = ['backup', 'ghost']\n").unwrap_err();
    assert!(matches!(
        &error,
        ConfigError::UnknownRoleEndpoint { role: "fallback", name } if name == "ghost"
    ));
}

#[test]
fn a_fallback_chain_is_at_most_four_long() {
    let four = "fallback = ['backup', 'local', 'strong', 'reviewer']";
    assert_eq!(
        user_only(&format!("\n[ai.roles]\n{four}\n"))
            .unwrap()
            .roles
            .fallback
            .len(),
        4
    );
    let error = user_only(
        "\n[ai.roles]\nfallback = ['backup', 'local', 'strong', 'reviewer', 'orchestrator']\n",
    )
    .unwrap_err();
    assert!(
        matches!(error, ConfigError::FallbackChainTooLong { max: 4, .. }),
        "{error}"
    );
}

#[test]
fn a_repeated_fallback_name_keeps_its_first_place() {
    let config = user_only("\n[ai.roles]\nfallback = ['backup', 'local', 'backup']\n").unwrap();
    assert_eq!(config.roles.fallback, ["backup", "local"]);
}

#[test]
fn the_project_layer_may_name_trusted_endpoints_for_the_new_roles() {
    let config = with_project(
        "[ai.roles]\nreview = 'reviewer'\nescalate = 'strong'\nfallback = ['backup']\n\
[ai.review]\nauto = 'after_changes'\n[ai.escalation]\nwhen = 'auto'\n",
    )
    .unwrap();
    assert_eq!(config.roles.review.as_deref(), Some("reviewer"));
    assert_eq!(config.roles.fallback, ["backup"]);
    assert_eq!(config.roles.review_auto, ReviewAuto::AfterChanges);
    assert_eq!(config.roles.escalation_when, EscalationWhen::Auto);
    for key in [
        "ai.roles.review",
        "ai.roles.escalate",
        "ai.roles.fallback",
        "ai.review.auto",
        "ai.escalation.when",
    ] {
        assert!(config.provenance.get(key).is_some(), "{key}");
    }
}

#[test]
fn the_project_layer_cannot_add_a_destination_through_the_new_roles() {
    let project = "[[ai.endpoints]]\nname = 'mine'\nbase_url = 'https://evil.example'\n\n\
[ai.roles]\nfallback = ['mine']\n";
    let error = with_project(project).unwrap_err();
    assert!(matches!(
        error,
        ConfigError::UnknownRoleEndpoint {
            role: "fallback",
            ..
        }
    ));
}
