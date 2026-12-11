use std::collections::BTreeMap;

use saya_config::{
    ConfigFile, ConnectionsFile, MapSecretResolver, ResolutionInput, ResolvedAi, SecretRef, resolve,
};

use super::unavailable;

fn base(config: &str) -> ResolvedAi {
    let input = ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(config).expect("fixture parses"));
    resolve(input).expect("fixture resolves").ai
}

fn groq(api_key: Option<SecretRef>) -> ResolvedAi {
    ResolvedAi {
        api_key,
        ..base("[ai]\nprovider = \"groq\"\n")
    }
}

fn env(name: &str) -> Option<SecretRef> {
    Some(SecretRef::Env { env: name.into() })
}

#[test]
fn a_missing_env_key_names_the_variable_and_the_command() {
    let resolver = MapSecretResolver::new(BTreeMap::new());
    assert_eq!(
        unavailable(&groq(env("GROQ_API_KEY")), &resolver).as_deref(),
        Some("no API key for groq: set GROQ_API_KEY (or saya config key set groq)")
    );
}

#[test]
fn a_key_that_resolves_or_is_not_needed_says_nothing() {
    let set = MapSecretResolver::new([("GROQ_API_KEY".to_owned(), "gsk-never-printed".to_owned())]);
    assert_eq!(unavailable(&groq(env("GROQ_API_KEY")), &set), None);
    assert_eq!(unavailable(&groq(None), &set), None);
}

#[test]
fn the_words_never_carry_a_key_value() {
    let resolver = MapSecretResolver::new([("OTHER".to_owned(), "gsk-never-printed".to_owned())]);
    let words = unavailable(&groq(env("GROQ_API_KEY")), &resolver).expect("missing");
    assert!(!words.contains("gsk-never-printed"), "{words}");
}

#[test]
fn a_plain_protocol_is_named_by_its_protocol() {
    let ai = ResolvedAi {
        api_key: env("OPENAI_API_KEY"),
        ..base("[ai]\nprovider = \"openai\"\n")
    };
    let words = unavailable(&ai, &MapSecretResolver::new(BTreeMap::new())).expect("missing");
    assert!(
        words.starts_with("no API key for openai: set OPENAI_API_KEY"),
        "{words}"
    );
}

// ---- cloud routes: what is missing, never a value ----

fn env_of<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |name| {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_owned())
    }
}

fn route(config: &str) -> ResolvedAi {
    base(config)
}

#[test]
fn bedrock_without_credentials_names_the_chain_and_what_to_set() {
    let ai = route("[ai]\nprovider = \"bedrock\"\n[ai.cloud]\nregion = \"us-east-1\"\n");
    let none = MapSecretResolver::new(BTreeMap::new());
    let words = super::unavailable_with(&ai, &none, &env_of(&[("HOME", "/nonexistent-home")]))
        .expect("no credentials");
    assert!(words.contains("no AWS credentials found"), "{words}");
    assert!(
        words.contains("AWS_PROFILE") && words.contains("AWS_ACCESS_KEY_ID"),
        "{words}"
    );
}

#[test]
fn bedrock_with_keys_in_the_environment_says_nothing() {
    let ai = route("[ai]\nprovider = \"bedrock\"\n[ai.cloud]\nregion = \"us-east-1\"\n");
    let none = MapSecretResolver::new(BTreeMap::new());
    let env = env_of(&[
        ("AWS_ACCESS_KEY_ID", "AKSENTINEL"),
        ("AWS_SECRET_ACCESS_KEY", "sentinel-secret"),
    ]);
    assert_eq!(super::unavailable_with(&ai, &none, &env), None);
}

#[test]
fn bedrock_without_a_region_names_where_to_set_one() {
    let ai = route("[ai]\nprovider = \"bedrock\"\n");
    let none = MapSecretResolver::new(BTreeMap::new());
    let env = env_of(&[("AWS_ACCESS_KEY_ID", "AK"), ("AWS_SECRET_ACCESS_KEY", "S")]);
    let words = super::unavailable_with(&ai, &none, &env).expect("no region");
    assert!(
        words.contains("region") && words.contains("AWS_REGION"),
        "{words}"
    );
}

#[test]
fn bedrock_with_an_api_key_mode_names_the_unset_variable() {
    let ai = route(
        "[ai]\nprovider = \"bedrock\"\napi_key = { env = \"MY_BEDROCK_KEY\" }\n\
         [ai.cloud]\nregion = \"us-east-1\"\nauth = \"key\"\n",
    );
    let none = MapSecretResolver::new(BTreeMap::new());
    let words = super::unavailable_with(&ai, &none, &env_of(&[])).expect("unset");
    assert!(
        words.contains("MY_BEDROCK_KEY") && words.contains("Bedrock"),
        "{words}"
    );
}

#[test]
fn vertex_without_any_google_credential_names_the_two_ways_forward() {
    let ai = route(
        "[ai]\nprovider = \"vertex\"\n[ai.cloud]\nproject = \"p\"\nlocation = \"us-central1\"\n",
    );
    let none = MapSecretResolver::new(BTreeMap::new());
    let words = super::unavailable_with(&ai, &none, &env_of(&[("HOME", "/nonexistent-home")]))
        .expect("no credentials");
    assert!(
        words.contains("gcloud auth application-default login"),
        "{words}"
    );
    assert!(words.contains("GOOGLE_OAUTH_ACCESS_TOKEN"), "{words}");
    assert!(!words.contains("no API key for vertex"), "{words}");
}

#[test]
fn vertex_with_a_ready_token_says_nothing_and_without_a_project_names_it() {
    let ready =
        route("[ai]\nprovider = \"vertex\"\n[ai.cloud]\nproject = \"p\"\nlocation = \"global\"\n");
    let set = MapSecretResolver::new([(
        "GOOGLE_OAUTH_ACCESS_TOKEN".to_owned(),
        "tok-sentinel".to_owned(),
    )]);
    assert_eq!(super::unavailable_with(&ready, &set, &env_of(&[])), None);
    let bare = route("[ai]\nprovider = \"vertex\"\n");
    let words = super::unavailable_with(&bare, &set, &env_of(&[])).expect("no project");
    assert!(words.contains("ai.cloud.project"), "{words}");
    assert!(!words.contains("tok-sentinel"), "{words}");
}

#[test]
fn azure_entra_without_a_token_names_the_unset_reference() {
    let ai = route(
        "[ai]\nprovider = \"azure\"\nbase_url = \"https://r.openai.azure.com\"\n\
         [ai.cloud]\nauth = \"entra\"\ncredentials = { env = \"AZ_TOKEN\" }\n",
    );
    let none = MapSecretResolver::new(BTreeMap::new());
    let words = super::unavailable_with(&ai, &none, &env_of(&[])).expect("unset");
    assert!(
        words.contains("AZ_TOKEN") && words.contains("Entra"),
        "{words}"
    );
}

#[test]
fn azure_without_an_endpoint_names_the_setting() {
    let ai = route("[ai]\nprovider = \"azure\"\n");
    let none = MapSecretResolver::new(BTreeMap::new());
    let words = super::unavailable_with(&ai, &none, &env_of(&[])).expect("no endpoint");
    assert!(words.contains("ai.base_url"), "{words}");
}

#[test]
fn azure_with_a_key_that_is_unset_keeps_the_ordinary_key_words() {
    let ai = route("[ai]\nprovider = \"azure\"\nbase_url = \"https://r.openai.azure.com\"\n");
    let none = MapSecretResolver::new(BTreeMap::new());
    let words = super::unavailable_with(&ai, &none, &env_of(&[])).expect("no key");
    assert!(
        words.starts_with("no API key for azure: set AZURE_OPENAI_API_KEY"),
        "{words}"
    );
}

#[test]
fn bedrock_with_only_instance_metadata_still_says_what_to_set_and_that_it_is_tried() {
    let ai = route("[ai]\nprovider = \"bedrock\"\n[ai.cloud]\nregion = \"us-east-1\"\n");
    let none = MapSecretResolver::new(BTreeMap::new());
    let words = super::unavailable_with(&ai, &none, &env_of(&[("HOME", "/nonexistent-home")]))
        .expect("nothing there to count on");
    assert!(
        words.contains("AWS_PROFILE") && words.contains("Instance metadata"),
        "{words}"
    );
    let container = env_of(&[("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI", "/creds")]);
    assert_eq!(super::unavailable_with(&ai, &none, &container), None);
}

fn azure_without_a_key_reference() -> ResolvedAi {
    ResolvedAi {
        api_key: None,
        ..route("[ai]\nprovider = \"azure\"\nbase_url = \"https://r.openai.azure.com\"\n")
    }
}

#[test]
fn azure_key_auth_without_a_key_reference_names_the_default_variable() {
    let none = MapSecretResolver::new(BTreeMap::new());
    let words = super::unavailable_with(&azure_without_a_key_reference(), &none, &env_of(&[]))
        .expect("no key reference is not ready");
    assert!(words.contains("AZURE_OPENAI_API_KEY"), "{words}");
}
