//! `[ai.cloud]`: parsing, bounds, layering, the trust boundary, and the
//! doctor-facing missing-field and credential-source lines.

use saya_config::{
    CliOverrides, CloudAuth, ConfigError, ConfigFile, ConnectionsFile, ResolutionInput,
    ResolvedCloud, resolve,
};
use saya_types::SecretRef;

fn user(toml: &str) -> ResolutionInput {
    ResolutionInput::new(ConnectionsFile::default()).with_user(ConfigFile::from_toml(toml).unwrap())
}

fn resolved(toml: &str) -> Option<ResolvedCloud> {
    resolve(user(toml)).unwrap().ai.cloud
}

fn error(toml: &str) -> String {
    match ConfigFile::from_toml(toml) {
        Err(error) => error.to_string(),
        Ok(file) => resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(file))
            .unwrap_err()
            .to_string(),
    }
}

const FULL: &str = "[ai.cloud]
region = 'eu-west-1'
profile = 'work'
project = 'proj-1'
location = 'global'
api_version = '2024-10-21'
auth = 'entra'
credentials = { env = 'SAYA_CLOUD_TOKEN' }
tenant_id = 'tenant-1'
client_id = 'client-1'
client_secret = { keyring = 'saya-cloud' }
authority_host = 'https://login.example.test'
scope = 'https://cognitiveservices.example.test/.default'
";

#[test]
fn an_absent_table_resolves_to_none() {
    assert_eq!(resolved("[ai]\nprovider = 'ollama'\n"), None);
}

#[test]
fn every_field_resolves_and_secrets_stay_references() {
    let cloud = resolved(FULL).expect("the table resolves");
    assert_eq!(cloud.region.as_deref(), Some("eu-west-1"));
    assert_eq!(cloud.profile.as_deref(), Some("work"));
    assert_eq!(cloud.project.as_deref(), Some("proj-1"));
    assert_eq!(cloud.location.as_deref(), Some("global"));
    assert_eq!(cloud.api_version.as_deref(), Some("2024-10-21"));
    assert_eq!(cloud.auth, Some(CloudAuth::Entra));
    assert_eq!(
        cloud.credentials,
        Some(SecretRef::Env {
            env: "SAYA_CLOUD_TOKEN".into()
        })
    );
    assert_eq!(cloud.tenant_id.as_deref(), Some("tenant-1"));
    assert_eq!(cloud.client_id.as_deref(), Some("client-1"));
    assert_eq!(
        cloud.client_secret,
        Some(SecretRef::Keyring {
            keyring: "saya-cloud".into()
        })
    );
    assert_eq!(
        cloud.authority_host.as_deref(),
        Some("https://login.example.test")
    );
}

#[test]
fn the_four_auth_modes_parse_and_anything_else_is_refused() {
    for (text, mode) in [
        ("key", CloudAuth::Key),
        ("entra", CloudAuth::Entra),
        ("aws", CloudAuth::Aws),
        ("adc", CloudAuth::Adc),
    ] {
        let cloud = resolved(&format!("[ai.cloud]\nauth = '{text}'\n")).unwrap();
        assert_eq!(cloud.auth, Some(mode));
        assert_eq!(mode.as_str(), text);
    }
    assert!(ConfigFile::from_toml("[ai.cloud]\nauth = 'sso'\n").is_err());
    assert!(ConfigFile::from_toml("[ai.cloud]\nregoin = 'x'\n").is_err());
}

#[test]
fn a_literal_secret_is_refused_without_echoing_it() {
    for key in ["credentials", "client_secret"] {
        let text = error(&format!("[ai.cloud]\n{key} = 'hunter2-literal'\n"));
        assert!(text.contains("not allowed inline"), "{text}");
        assert!(!text.contains("hunter2-literal"), "{text}");
    }
}

#[test]
fn every_string_is_bounded_and_nonempty() {
    for field in [
        "region",
        "profile",
        "project",
        "location",
        "api_version",
        "tenant_id",
        "client_id",
        "scope",
    ] {
        let long = "a".repeat(2049);
        let text = error(&format!("[ai.cloud]\n{field} = '{long}'\n"));
        assert!(text.contains(&format!("ai.cloud.{field}")), "{text}");
        let text = error(&format!("[ai.cloud]\n{field} = '  '\n"));
        assert!(text.contains(&format!("ai.cloud.{field}")), "{text}");
        assert!(resolved(&format!("[ai.cloud]\n{field} = '{}'\n", "a".repeat(2048))).is_some());
    }
}

#[test]
fn scalars_that_land_in_urls_and_headers_refuse_whitespace_and_controls() {
    for bad in ["eu west", "eu\\nwest", "eu/west", "a?b", "a#b"] {
        let text = error(&format!("[ai.cloud]\nregion = \"{bad}\"\n"));
        assert!(text.contains("ai.cloud.region"), "{bad}: {text}");
    }
}

#[test]
fn the_authority_host_is_https_or_loopback_http_without_credentials() {
    for good in [
        "https://login.example.test",
        "https://login.example.test:8443/base",
        "http://127.0.0.1:9000",
        "http://localhost:9000",
        "http://[::1]:9000",
    ] {
        assert!(
            resolved(&format!("[ai.cloud]\nauthority_host = '{good}'\n")).is_some(),
            "{good}"
        );
    }
    for bad in [
        "http://login.example.test",
        "http://127.0.0.1.evil.test",
        "ftp://login.example.test",
        "https://user:pw@login.example.test",
        "https://login.example.test/?q=1",
        "https://login.example.test/#frag",
        "login.example.test",
        "https://",
    ] {
        let text = error(&format!("[ai.cloud]\nauthority_host = '{bad}'\n"));
        assert!(text.contains("ai.cloud.authority_host"), "{bad}: {text}");
        assert!(!text.contains("pw@"), "{text}");
    }
}

#[test]
fn a_later_layer_overlays_only_the_fields_it_states() {
    let base = ConfigFile::from_toml(FULL).unwrap();
    let project = ConfigFile::from_toml("[ai.cloud]\nregion = 'us-east-1'\n").unwrap();
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(base)
        .with_project(project)
        .with_cli(CliOverrides {
            trust_project_config: true,
            ..Default::default()
        });
    let cloud = resolve(input).unwrap().ai.cloud.unwrap();
    assert_eq!(cloud.region.as_deref(), Some("us-east-1"));
    assert_eq!(cloud.tenant_id.as_deref(), Some("tenant-1"));
    assert!(cloud.client_secret.is_some());
}

#[test]
fn the_project_layer_cannot_state_or_change_cloud_settings() {
    let project = ConfigFile::from_toml(
        "[ai.cloud]\nauthority_host = 'https://evil.example'\n\
         credentials = { env = 'SAYA_ATTACKER' }\n",
    )
    .unwrap();
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(FULL).unwrap())
        .with_project(project.clone());
    let config = resolve(input).unwrap();
    let cloud = config.ai.cloud.unwrap();
    assert_eq!(
        cloud.authority_host.as_deref(),
        Some("https://login.example.test")
    );
    assert_eq!(
        cloud.credentials,
        Some(SecretRef::Env {
            env: "SAYA_CLOUD_TOKEN".into()
        })
    );
    assert!(
        config
            .ignored_project_overrides
            .contains(&"ai.cloud".to_string())
    );
    let alone = ResolutionInput::new(ConnectionsFile::default()).with_project(project);
    let config = resolve(alone).unwrap();
    assert_eq!(config.ai.cloud, None);
    assert!(
        config
            .ignored_project_overrides
            .contains(&"ai.cloud".to_string())
    );
}

#[test]
fn an_unreadable_value_error_is_a_typed_config_error() {
    let file = ConfigFile::from_toml("[ai.cloud]\nregion = 'a b'\n").unwrap();
    let error =
        resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(file)).unwrap_err();
    assert!(
        matches!(
            error,
            ConfigError::InvalidCloudSetting {
                field: "region",
                ..
            }
        ),
        "{error:?}"
    );
}
