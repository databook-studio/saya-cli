//! The Bedrock provider built from `[ai]` and `[ai.cloud]`. The credential
//! chain and the region read an injected lookup, so no test touches the
//! process environment, and a hosted runtime cannot be reached from a test:
//! each case points the base URL at a loopback server and reads what went out.

use super::cloud_tests::{resolved_ai, resolver, serve};
use saya_agent::{ChatMessage, ChatRequest};
use saya_config::ResolvedAi;
use std::{cell::RefCell, collections::HashMap};

fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |name| map.get(name).cloned()
}

fn bedrock(root: &str, cloud: &str) -> ResolvedAi {
    let mut ai = resolved_ai(&format!(
        "[ai]\nprovider = 'bedrock'\nbase_url = '{root}'\n{cloud}"
    ));
    ai.retry_delays_ms = Vec::new();
    ai
}

fn error_of(ai: &ResolvedAi, secrets: &[(&str, &str)], env: &[(&str, &str)]) -> String {
    match super::build_with_env(ai, &resolver(secrets), &lookup(env)) {
        Ok(_) => panic!("the provider must not build"),
        Err(error) => error.to_string(),
    }
}

async fn send(ai: &ResolvedAi, secrets: &[(&str, &str)], env: &[(&str, &str)]) {
    let provider = super::build_with_env(ai, &resolver(secrets), &lookup(env)).expect("builds");
    let _ = provider
        .complete(ChatRequest::new(
            ai.model.clone(),
            vec![ChatMessage::text("user", "hello")],
        ))
        .await;
}

#[tokio::test]
async fn an_api_key_reference_is_sent_as_a_bearer_token_to_the_regional_model_path() {
    let (root, server) = serve(vec![(400, "{}")]);
    let ai = bedrock(
        &root,
        "api_key = { env = 'BEDROCK_KEY' }\n[ai.cloud]\nregion = 'eu-west-1'\n",
    );
    send(&ai, &[("BEDROCK_KEY", "absk-sentinel")], &[]).await;
    let seen = server.join().unwrap();
    assert!(
        seen[0].starts_with("post /model/amazon.nova-lite-v1%3a0/converse-stream "),
        "{}",
        seen[0]
    );
    assert!(
        seen[0].contains("authorization: bearer absk-sentinel"),
        "{}",
        seen[0]
    );
    assert!(!seen[0].contains("x-amz-date"), "{}", seen[0]);
}

#[tokio::test]
async fn the_environment_chain_signs_with_the_region_from_aws_region() {
    let (root, server) = serve(vec![(400, "{}")]);
    let ai = bedrock(&root, "");
    let env = [
        ("AWS_REGION", "ap-southeast-2"),
        ("AWS_ACCESS_KEY_ID", "AKENVSENTINEL"),
        ("AWS_SECRET_ACCESS_KEY", "secret-sentinel-0042"),
        ("AWS_SESSION_TOKEN", "session-sentinel"),
    ];
    send(&ai, &[], &env).await;
    let seen = server.join().unwrap();
    assert!(
        seen[0].contains("credential=akenvsentinel/")
            && seen[0].contains("/ap-southeast-2/bedrock/aws4_request"),
        "{}",
        seen[0]
    );
    assert!(
        seen[0].contains("x-amz-security-token: session-sentinel"),
        "{}",
        seen[0]
    );
    assert!(!seen[0].contains("secret-sentinel-0042"), "{}", seen[0]);
}

#[test]
fn a_stated_api_key_means_the_credential_chain_is_never_read() {
    let ai = bedrock(
        "http://127.0.0.1:1",
        "api_key = { env = 'K' }\n[ai.cloud]\nregion = 'us-east-1'\n",
    );
    let asked = RefCell::new(Vec::new());
    let env = |name: &str| {
        asked.borrow_mut().push(name.to_owned());
        None
    };
    super::build_with_env(&ai, &resolver(&[("K", "absk")]), &env).expect("builds");
    assert!(asked.borrow().is_empty(), "read {:?}", asked.borrow());
}

#[test]
fn a_provider_other_than_bedrock_never_reads_the_aws_environment() {
    let ai = resolved_ai("[ai]\nprovider = 'ollama'\n");
    let asked = RefCell::new(Vec::new());
    let env = |name: &str| {
        asked.borrow_mut().push(name.to_owned());
        None
    };
    super::build_with_env(&ai, &resolver(&[]), &env).expect("builds");
    assert!(asked.borrow().is_empty(), "read {:?}", asked.borrow());
}

#[test]
fn a_missing_region_names_the_settings_that_would_supply_it() {
    let ai = bedrock("http://127.0.0.1:1", "api_key = { env = 'K' }\n");
    let error = error_of(&ai, &[("K", "absk")], &[]);
    assert!(
        error.contains("ai.cloud.region") && error.contains("AWS_REGION"),
        "{error}"
    );
}

#[test]
fn missing_credentials_name_the_places_tried_and_the_export_workaround() {
    let ai = bedrock("http://127.0.0.1:1", "[ai.cloud]\nregion = 'us-east-1'\n");
    let error = error_of(
        &ai,
        &[],
        &[
            ("HOME", "/nonexistent-home"),
            ("AWS_EC2_METADATA_DISABLED", "true"),
        ],
    );
    assert!(
        error.contains("AWS_ACCESS_KEY_ID") && error.contains("aws configure export-credentials"),
        "{error}"
    );
}

#[test]
fn an_unresolvable_api_key_is_a_value_free_error() {
    let ai = bedrock(
        "http://127.0.0.1:1",
        "api_key = { env = 'NOPE' }\n[ai.cloud]\nregion = 'us-east-1'\n",
    );
    let error = error_of(
        &ai,
        &[],
        &[("AWS_ACCESS_KEY_ID", "AKX"), ("AWS_SECRET_ACCESS_KEY", "S")],
    );
    assert!(error.contains("API key unavailable"), "{error}");
}

#[test]
fn an_auth_mode_that_is_not_a_bedrock_setting_is_refused() {
    let ai = bedrock(
        "http://127.0.0.1:1",
        "[ai.cloud]\nregion = 'us-east-1'\nauth = 'entra'\n",
    );
    let error = error_of(&ai, &[], &[]);
    assert!(
        error.contains("entra") && error.contains("Bedrock"),
        "{error}"
    );
    let ai = bedrock(
        "http://127.0.0.1:1",
        "[ai.cloud]\nregion = 'us-east-1'\nauth = 'key'\n",
    );
    let error = error_of(&ai, &[], &[]);
    assert!(error.contains("api_key"), "{error}");
}

#[test]
fn the_profile_in_ai_cloud_selects_the_shared_file_section() {
    let dir = std::env::temp_dir().join(format!("saya-bedrock-profile-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("credentials");
    std::fs::write(
        &file,
        "[default]\naws_access_key_id=AKDEFAULT\naws_secret_access_key=S1\n[work]\naws_access_key_id=AKWORK\naws_secret_access_key=S2\n",
    )
    .unwrap();
    let ai = bedrock(
        "http://127.0.0.1:1",
        "[ai.cloud]\nregion = 'us-east-1'\nprofile = 'missing'\n",
    );
    let path = file.to_str().unwrap();
    let error = error_of(&ai, &[], &[("AWS_SHARED_CREDENTIALS_FILE", path)]);
    assert!(error.contains("[missing]"), "{error}");
    let ai = bedrock(
        "http://127.0.0.1:1",
        "[ai.cloud]\nregion = 'us-east-1'\nprofile = 'work'\n",
    );
    super::build_with_env(
        &ai,
        &resolver(&[]),
        &lookup(&[("AWS_SHARED_CREDENTIALS_FILE", path)]),
    )
    .expect("the work profile builds");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_keys_the_container_endpoint_builds_lazily_and_names_no_value() {
    let ai = bedrock("http://127.0.0.1:1", "[ai.cloud]\nregion = 'us-east-1'\n");
    let env = [
        ("HOME", "/nonexistent-home"),
        (
            "AWS_CONTAINER_CREDENTIALS_FULL_URI",
            "http://127.0.0.1:1/creds",
        ),
        ("AWS_CONTAINER_AUTHORIZATION_TOKEN", "tok-secret-1"),
    ];
    // Nothing is contacted while building: port 1 would refuse.
    assert!(super::build_with_env(&ai, &resolver(&[]), &lookup(&env)).is_ok());
}
