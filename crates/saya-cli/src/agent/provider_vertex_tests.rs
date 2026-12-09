//! The Vertex AI route through the same `build` as every provider: the ready
//! token and the Application Default Credentials file, each against loopback
//! servers, and the credential-file location rules as a table.

use super::cloud_tests::{resolved_ai, resolver, serve};
use saya_agent::{ChatMessage, ChatRequest};
use saya_config::ResolvedAi;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

const REPLY: &str = "{\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"ok\"}]}}]}";
const TOKEN: &str =
    "{\"token_type\":\"Bearer\",\"expires_in\":3599,\"access_token\":\"minted-token-1\"}";
const PATH: &str = "post /v1/projects/my-proj/locations/us-central1/publishers/google/models/gemini-2.5-flash:generatecontent ";

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "saya-vertex-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn vertex(api_root: &str, extra_cloud: &str) -> ResolvedAi {
    let mut ai = resolved_ai(&format!(
        "[ai]\nprovider = 'vertex'\nbase_url = '{api_root}'\n\
         [ai.cloud]\nproject = 'my-proj'\nlocation = 'us-central1'\n{extra_cloud}"
    ));
    ai.retry_delays_ms = Vec::new();
    ai
}

fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
    let map: BTreeMap<String, String> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    move |name| map.get(name).cloned()
}

async fn send(ai: &ResolvedAi, secrets: &[(&str, &str)], env: &dyn Fn(&str) -> Option<String>) {
    let provider = super::build_with_env(ai, &resolver(secrets), env).expect("the provider builds");
    let _ = provider
        .complete(ChatRequest::new(
            ai.model.clone(),
            vec![ChatMessage::text("user", "hello")],
        ))
        .await;
}

fn error_of(
    ai: &ResolvedAi,
    secrets: &[(&str, &str)],
    env: &dyn Fn(&str) -> Option<String>,
) -> String {
    match super::build_with_env(ai, &resolver(secrets), env) {
        Ok(_) => panic!("the provider must not build"),
        Err(error) => error.to_string(),
    }
}

fn authorized_user(kind: &str) -> String {
    format!(
        "{{\"type\":\"{kind}\",\"client_id\":\"cid\",\"client_secret\":\"csecret\",\
         \"refresh_token\":\"rtoken\"}}"
    )
}

#[tokio::test]
async fn a_ready_token_is_sent_as_a_bearer_to_the_publisher_model_and_no_file_is_read() {
    let (root, server) = serve(vec![(200, REPLY)]);
    let ai = vertex(&root, "credentials = { env = 'SAYA_GCP_TOKEN' }\n");
    // The credentials file named here does not exist: a ready token never reads it.
    let env = env_of(&[("GOOGLE_APPLICATION_CREDENTIALS", "/nonexistent/adc.json")]);
    send(&ai, &[("SAYA_GCP_TOKEN", "ready-sentinel")], &env).await;
    let seen = server.join().unwrap();
    assert!(seen[0].starts_with(PATH), "{}", seen[0]);
    assert!(
        seen[0].contains("authorization: bearer ready-sentinel"),
        "{}",
        seen[0]
    );
    assert!(!seen[0].contains("x-goog-api-key"), "{}", seen[0]);
}

#[tokio::test]
async fn the_conventional_token_variable_is_a_ready_token_when_no_reference_is_stated() {
    let (root, server) = serve(vec![(200, REPLY)]);
    let ai = vertex(&root, "");
    send(
        &ai,
        &[("GOOGLE_OAUTH_ACCESS_TOKEN", "env-sentinel")],
        &env_of(&[]),
    )
    .await;
    let seen = server.join().unwrap();
    assert!(
        seen[0].contains("authorization: bearer env-sentinel"),
        "{}",
        seen[0]
    );
}

#[tokio::test]
async fn an_authorized_user_file_signs_in_through_the_stated_host_then_calls_the_api() {
    let scratch = Scratch::new();
    let file = scratch.write("adc.json", &authorized_user("authorized_user"));
    let (authority, tokens) = serve(vec![(200, TOKEN)]);
    let (root, api) = serve(vec![(200, REPLY)]);
    let ai = vertex(&root, &format!("authority_host = '{authority}'\n"));
    let env = env_of(&[("GOOGLE_APPLICATION_CREDENTIALS", file.to_str().unwrap())]);
    send(&ai, &[], &env).await;
    let token_request = tokens.join().unwrap().remove(0);
    assert!(token_request.starts_with("post /token "), "{token_request}");
    assert!(
        token_request.contains("refresh_token=rtoken"),
        "{token_request}"
    );
    let api_request = api.join().unwrap().remove(0);
    assert!(
        api_request.contains("authorization: bearer minted-token-1"),
        "{api_request}"
    );
    assert!(!api_request.contains("rtoken") && !api_request.contains("csecret"));
}

#[tokio::test]
async fn the_credentials_file_quota_project_is_sent_and_a_ready_token_sends_none() {
    let scratch = Scratch::new();
    let text = authorized_user("authorized_user").replace(
        "\"rtoken\"",
        "\"rtoken\",\"quota_project_id\":\"billing-proj\"",
    );
    let file = scratch.write("adc.json", &text);
    let (authority, _tokens) = serve(vec![(200, TOKEN)]);
    let (root, api) = serve(vec![(200, REPLY)]);
    let ai = vertex(&root, &format!("authority_host = '{authority}'\n"));
    let env = env_of(&[("GOOGLE_APPLICATION_CREDENTIALS", file.to_str().unwrap())]);
    send(&ai, &[], &env).await;
    let seen = api.join().unwrap();
    assert!(
        seen[0].contains("x-goog-user-project: billing-proj"),
        "{}",
        seen[0]
    );

    let (root, api) = serve(vec![(200, REPLY)]);
    let ai = vertex(&root, "credentials = { env = 'SAYA_GCP_TOKEN' }\n");
    send(&ai, &[("SAYA_GCP_TOKEN", "ready")], &env_of(&[])).await;
    assert!(!api.join().unwrap()[0].contains("x-goog-user-project"));
}

#[test]
fn a_service_account_file_is_refused_clearly_and_a_missing_file_names_its_path() {
    let scratch = Scratch::new();
    let file = scratch.write("sa.json", &authorized_user("service_account"));
    let ai = vertex("http://127.0.0.1:9", "");
    let error = error_of(
        &ai,
        &[],
        &env_of(&[("GOOGLE_APPLICATION_CREDENTIALS", file.to_str().unwrap())]),
    );
    assert!(error.contains("not supported in this release"), "{error}");
    assert!(
        !error.contains("rtoken") && !error.contains("csecret"),
        "{error}"
    );

    let missing = scratch.0.join("missing.json");
    let error = error_of(
        &ai,
        &[],
        &env_of(&[("GOOGLE_APPLICATION_CREDENTIALS", missing.to_str().unwrap())]),
    );
    assert!(error.contains("missing.json"), "{error}");
    assert!(
        error.contains("gcloud auth application-default login"),
        "{error}"
    );
    let error = error_of(&ai, &[], &env_of(&[]));
    assert!(
        error.contains("gcloud auth application-default login"),
        "{error}"
    );
}

#[test]
fn an_unfinished_vertex_config_names_the_missing_settings() {
    let ai = resolved_ai("[ai]\nprovider = 'vertex'\n");
    let error = error_of(&ai, &[], &env_of(&[]));
    assert!(error.contains("ai.cloud.project"), "{error}");
}

#[test]
fn the_credentials_file_is_found_by_the_documented_order() {
    let home = Some(PathBuf::from("/home/u"));
    let adc =
        |pairs: &[(&str, &str)], home: Option<&Path>| super::vertex::adc_path(&env_of(pairs), home);
    assert_eq!(
        adc(
            &[
                ("GOOGLE_APPLICATION_CREDENTIALS", "/x/adc.json"),
                ("CLOUDSDK_CONFIG", "/c")
            ],
            home.as_deref()
        ),
        Some(PathBuf::from("/x/adc.json"))
    );
    assert_eq!(
        adc(&[("CLOUDSDK_CONFIG", "/c")], home.as_deref()),
        Some(PathBuf::from("/c/application_default_credentials.json"))
    );
    assert_eq!(
        adc(&[("GOOGLE_APPLICATION_CREDENTIALS", " ")], home.as_deref()),
        Some(PathBuf::from(
            "/home/u/.config/gcloud/application_default_credentials.json"
        ))
    );
    assert_eq!(adc(&[], None), None);
}

#[tokio::test]
async fn a_claude_model_selects_the_anthropic_publisher_and_its_body_dialect() {
    let (root, server) = serve(vec![(200, "{}")]);
    let mut ai = resolved_ai(&format!(
        "[ai]\nprovider = 'vertex'\nmodel = 'claude-sonnet-4@20250514'\nbase_url = '{root}'\n\
         [ai.cloud]\nproject = 'my-proj'\nlocation = 'us-east5'\n\
         credentials = {{ env = 'SAYA_GCP_TOKEN' }}\n"
    ));
    ai.retry_delays_ms = Vec::new();
    send(&ai, &[("SAYA_GCP_TOKEN", "ready-sentinel")], &env_of(&[])).await;
    let seen = server.join().unwrap();
    assert!(
        seen[0].starts_with("post /v1/projects/my-proj/locations/us-east5/publishers/anthropic/models/claude-sonnet-4@20250514:streamrawpredict "),
        "{}",
        seen[0]
    );
    assert!(
        seen[0].contains("authorization: bearer ready-sentinel"),
        "{}",
        seen[0]
    );
    assert!(!seen[0].contains("x-api-key"), "{}", seen[0]);
    assert!(
        seen[0].contains("\"anthropic_version\":\"vertex-2023-10-16\""),
        "{}",
        seen[0]
    );
    assert!(!seen[0].contains("\"model\""), "{}", seen[0]);
}

#[test]
fn only_a_claude_model_name_selects_the_anthropic_wire() {
    for (model, anthropic) in [
        ("claude-3-5-haiku@20241022", true),
        ("Claude-Opus-4", true),
        ("gemini-2.5-pro", false),
        ("my-claude-tuned", false),
        ("", false),
    ] {
        assert_eq!(super::vertex::is_claude(model), anthropic, "{model}");
    }
}
