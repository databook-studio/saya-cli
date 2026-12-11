//! Which cloud routes the configuration in force can switch to as they are:
//! the same completeness the missing-key line and doctor use, so a route that
//! is configured by hand switches and one that is incomplete does not.

use std::collections::BTreeMap;

use saya_config::{
    ConfigFile, ConnectionsFile, MapSecretResolver, ResolutionInput, ResolvedAi, resolve,
};

use super::{ReadyRoute, ready_routes_with};
use crate::setup::cloud_route::CloudChoice;

fn ai(config: &str) -> ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(config).expect("fixture parses"));
    resolve(input).expect("fixture resolves").ai
}

fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |name| {
        pairs
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| (*v).to_owned())
    }
}

const KEYS: &[(&str, &str)] = &[
    ("AWS_ACCESS_KEY_ID", "AKSENTINEL"),
    ("AWS_SECRET_ACCESS_KEY", "s3cret"),
];
const NOTHING: &[(&str, &str)] = &[("HOME", "/nonexistent-home")];

fn ready(config: &str, secrets: &[(&str, &str)], env: &'static [(&str, &str)]) -> Vec<ReadyRoute> {
    let resolver = MapSecretResolver::new(
        secrets
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned())),
    );
    ready_routes_with(&ai(config), &resolver, &env_of(env))
}

fn routes(ready: &[ReadyRoute]) -> Vec<CloudChoice> {
    ready.iter().map(|ready| ready.route).collect()
}

#[test]
fn a_hand_configured_bedrock_table_is_ready_under_another_provider() {
    let config = "[ai]\nprovider = \"openai\"\n[ai.cloud]\nregion = \"us-east-1\"\n";
    let found = ready(config, &[], KEYS);
    assert_eq!(routes(&found), [CloudChoice::Bedrock]);
    assert_eq!(found[0].provider, "bedrock");
    assert_eq!(found[0].endpoint, None);
    assert_eq!(
        found[0].model,
        saya_config::default_model(saya_config::AiProvider::Bedrock)
    );
}

#[test]
fn bedrock_without_credentials_or_a_region_is_not_ready() {
    let no_keys = "[ai]\nprovider = \"bedrock\"\n[ai.cloud]\nregion = \"us-east-1\"\n";
    assert!(ready(no_keys, &[], NOTHING).is_empty());
    let no_region = "[ai]\nprovider = \"bedrock\"\n";
    assert!(ready(no_region, &[], KEYS).is_empty());
    assert!(
        ready("[ai]\nprovider = \"openai\"\n", &[], KEYS).is_empty(),
        "no cloud table at all"
    );
}

#[test]
fn a_session_on_bedrock_keeps_its_own_model() {
    let config = "[ai]\nprovider = \"bedrock\"\nmodel = \"anthropic.claude-x\"\n[ai.cloud]\nregion = \"us-east-1\"\n";
    assert_eq!(ready(config, &[], KEYS)[0].model, "anthropic.claude-x");
}

#[test]
fn azure_and_vertex_are_ready_only_when_the_config_is_on_that_route_and_complete() {
    let azure =
        "[ai]\nprovider = \"azure\"\nmodel = \"d\"\nbase_url = \"https://r.openai.azure.com\"\n";
    let found = ready(azure, &[("AZURE_OPENAI_API_KEY", "k")], NOTHING);
    assert_eq!(routes(&found), [CloudChoice::Azure]);
    assert_eq!(found[0].provider, "openai_compatible");
    assert_eq!(found[0].preset.as_deref(), Some("azure"));
    assert_eq!(
        found[0].endpoint.as_deref(),
        Some("https://r.openai.azure.com")
    );
    assert_eq!(found[0].model, "d");
    assert!(ready(azure, &[], NOTHING).is_empty(), "the key is unset");

    let vertex =
        "[ai]\nprovider = \"vertex\"\n[ai.cloud]\nproject = \"p\"\nlocation = \"global\"\n";
    let found = ready(vertex, &[("GOOGLE_OAUTH_ACCESS_TOKEN", "t")], NOTHING);
    assert_eq!(routes(&found), [CloudChoice::Vertex]);
    assert_eq!(found[0].provider, "gemini");
    assert!(
        ready(vertex, &[], NOTHING).is_empty(),
        "no token and no ADC file"
    );
    let elsewhere =
        "[ai]\nprovider = \"groq\"\n[ai.cloud]\nproject = \"p\"\nlocation = \"global\"\n";
    assert!(ready(elsewhere, &[("GOOGLE_OAUTH_ACCESS_TOKEN", "t")], NOTHING).is_empty());
}

#[test]
fn readiness_never_carries_a_value() {
    let config = "[ai]\nprovider = \"openai\"\n[ai.cloud]\nregion = \"us-east-1\"\n";
    let shown = format!("{:?}", ready(config, &[], KEYS));
    assert!(
        !shown.contains("AKSENTINEL") && !shown.contains("s3cret"),
        "{shown}"
    );
    let _ = BTreeMap::<u8, u8>::new();
}

#[test]
fn instance_metadata_alone_is_not_ready_but_a_container_endpoint_variable_is() {
    let config = "[ai]\nprovider = \"bedrock\"\n[ai.cloud]\nregion = \"us-east-1\"\n";
    assert!(
        ready(config, &[], NOTHING).is_empty(),
        "IMDS cannot be known without contacting it"
    );
    const CONTAINER: &[(&str, &str)] = &[("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI", "/creds")];
    assert_eq!(
        routes(&ready(config, &[], CONTAINER)),
        [CloudChoice::Bedrock]
    );
}

#[test]
fn azure_key_auth_needs_a_key_reference_that_resolves() {
    let config = "[ai]\nprovider = \"azure\"\nmodel = \"d\"\n\
                  base_url = \"https://r.openai.azure.com\"\n";
    let with_key = ai(config);
    let without = ResolvedAi {
        api_key: None,
        ..ai(config)
    };
    let found = MapSecretResolver::new([("AZURE_OPENAI_API_KEY".to_owned(), "k".to_owned())]);
    let none = MapSecretResolver::new(BTreeMap::new());
    let nothing = |_: &str| None;
    let routes_of =
        |ai: &ResolvedAi, resolver: &MapSecretResolver| ready_routes_with(ai, resolver, &nothing);
    assert_eq!(routes_of(&with_key, &found).len(), 1, "a key that resolves");
    assert!(
        routes_of(&with_key, &none).is_empty(),
        "a key that is unset"
    );
    assert!(routes_of(&without, &found).is_empty(), "no key reference");
}
