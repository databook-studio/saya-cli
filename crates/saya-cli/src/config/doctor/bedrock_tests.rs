use super::{credentials, endpoint, lines};
use saya_config::{ConfigFile, ConnectionsFile, ResolutionInput, ResolvedAi, resolve};
use std::collections::HashMap;

fn ai(config: &str) -> ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(config).unwrap());
    resolve(input).unwrap().ai
}

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |name| map.get(name).cloned()
}

const KEYS: [(&str, &str); 2] = [
    ("AWS_ACCESS_KEY_ID", "AKDOCTORSENTINEL"),
    ("AWS_SECRET_ACCESS_KEY", "secret-doctor-sentinel"),
];

#[test]
fn the_region_and_the_credential_source_are_named_without_a_value() {
    let ai = ai("[ai]\nprovider = 'bedrock'\n[ai.cloud]\nregion = 'eu-west-1'\n");
    let text = lines(&ai, &env(&KEYS)).join("\n");
    assert!(
        text.contains("ai cloud: Amazon Bedrock auth aws, region eu-west-1 (ai.cloud.region)"),
        "{text}"
    );
    assert!(
        text.contains("  ai cloud: credentials: AWS credentials from environment variables AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY"),
        "{text}"
    );
    assert!(
        text.contains("endpoint bedrock-runtime.eu-west-1.amazonaws.com"),
        "{text}"
    );
    assert!(!text.contains("AKDOCTORSENTINEL") && !text.contains("secret-doctor-sentinel"));
}

#[test]
fn a_bedrock_api_key_reference_is_named_by_its_redacted_label() {
    let ai = ai(
        "[ai]\nprovider = 'bedrock'\napi_key = { env = 'BEDROCK_KEY' }\n\
         [ai.cloud]\nregion = 'us-east-1'\n",
    );
    // The chain is not consulted when a key reference is stated.
    let text = lines(&ai, &env(&[])).join("\n");
    assert!(
        text.contains("  ai cloud: credentials: Bedrock API key from env:BEDROCK_KEY"),
        "{text}"
    );
}

#[test]
fn the_region_falls_back_to_the_environment_and_says_which_variable() {
    let ai = ai("[ai]\nprovider = 'bedrock'\n");
    let mut pairs = KEYS.to_vec();
    pairs.push(("AWS_REGION", "ap-south-1"));
    let text = lines(&ai, &env(&pairs)).join("\n");
    assert!(text.contains("region ap-south-1 (AWS_REGION)"), "{text}");
}

/// Nothing configured, and no instance metadata to find one in.
const NONE: [(&str, &str); 2] = [
    ("HOME", "/nonexistent-home"),
    ("AWS_EC2_METADATA_DISABLED", "true"),
];

#[test]
fn a_missing_region_and_missing_credentials_are_named_not_guessed() {
    let ai = ai("[ai]\nprovider = 'bedrock'\n");
    let text = lines(&ai, &env(&NONE)).join("\n");
    assert!(
        text.contains("  ai cloud: no AWS region: set ai.cloud.region"),
        "{text}"
    );
    assert!(
        text.contains("  ai cloud: credentials: no AWS credentials found"),
        "{text}"
    );
    assert!(text.contains("aws configure export-credentials"), "{text}");
}

#[test]
fn the_profile_is_named_and_an_auth_mode_from_another_cloud_is_flagged() {
    let ai = ai("[ai]\nprovider = 'bedrock'\n[ai.cloud]\nregion = 'us-east-1'\nauth = 'entra'\n");
    let text = lines(&ai, &env(&KEYS)).join("\n");
    assert!(
        text.contains("  ai cloud: auth = \"entra\" is not a Bedrock setting"),
        "{text}"
    );
    let ai =
        self::ai("[ai]\nprovider = 'bedrock'\n[ai.cloud]\nregion = 'us-east-1'\nauth = 'key'\n");
    let text = lines(&ai, &env(&KEYS)).join("\n");
    assert!(text.contains("auth = \"key\" needs [ai] api_key"), "{text}");
}

#[test]
fn credentials_and_endpoint_are_available_to_the_ai_task() {
    let ai = ai("[ai]\nprovider = 'bedrock'\n[ai.cloud]\nregion = 'us-east-1'\n");
    let source = credentials(&ai, &env(&KEYS)).unwrap();
    assert!(source.contains("AWS_ACCESS_KEY_ID") && !source.contains("AKDOCTORSENTINEL"));
    assert!(credentials(&ai, &env(&NONE)).is_err());
    assert_eq!(
        endpoint(&ai, &env(&[])).as_deref(),
        Some("bedrock-runtime.us-east-1.amazonaws.com")
    );
    let without = self::ai("[ai]\nprovider = 'bedrock'\n");
    assert_eq!(endpoint(&without, &env(&[])), None);
}

#[test]
fn a_provider_other_than_bedrock_gets_no_bedrock_lines() {
    let ai = ai("[ai]\nprovider = 'ollama'\n");
    assert!(lines(&ai, &env(&KEYS)).is_empty());
}

#[test]
fn bedrock_without_a_base_url_points_at_the_regional_runtime_not_none() {
    let lines = super::super::details::provider_lines(
        saya_config::AiProvider::Bedrock,
        None,
        false,
        None,
        None,
        saya_config::CompactionMode::Auto,
    );
    let text = lines.join("\n");
    assert!(!text.contains("configured endpoint: none"), "{text}");
    assert!(
        text.contains("configured endpoint: the regional Bedrock runtime"),
        "{text}"
    );
    assert!(
        !text.contains("unauthenticated"),
        "the credential chain, not an api_key, authenticates: {text}"
    );
}

#[test]
fn a_remote_source_is_named_without_being_contacted_or_valued() {
    let ai = ai("[ai]\nprovider = 'bedrock'\n[ai.cloud]\nregion = 'us-east-1'\n");
    let container = [
        ("HOME", "/nonexistent-home"),
        (
            "AWS_CONTAINER_CREDENTIALS_FULL_URI",
            "http://127.0.0.1:1/secret-path",
        ),
        ("AWS_CONTAINER_AUTHORIZATION_TOKEN", "tok-secret-9"),
    ];
    let text = lines(&ai, &env(&container)).join("\n");
    assert!(
        text.contains("credentials: AWS credentials from container endpoint"),
        "{text}"
    );
    assert!(
        !text.contains("tok-secret-9") && !text.contains("secret-path"),
        "{text}"
    );
    let text = lines(&ai, &env(&[("HOME", "/nonexistent-home")])).join("\n");
    assert!(
        text.contains("credentials: AWS credentials from instance metadata"),
        "{text}"
    );
}
