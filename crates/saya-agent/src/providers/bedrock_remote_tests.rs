//! The AWS chain's last links through `BedrockAuth`: order, laziness, and a
//! real signed request carrying credentials from a fake container endpoint.

use super::{
    BedrockProvider, ProviderSettings,
    aws_remote_tests::{SECRET, creds_json, env, expiry},
    bedrock_auth::{BedrockAuth, bedrock_credential_source},
    bedrock_frame_fixture::event,
    loopback::{Reply, header, serve},
};
use crate::{ChatMessage, ChatProvider, ChatRequest};
use std::{fs, time::Duration};

const MODEL: &str = "amazon.nova-lite-v1:0";
const HOME: (&str, &str) = ("HOME", "/nonexistent-home-for-tests");

fn answer() -> Reply {
    let body = [
        event("messageStart", r#"{"role":"assistant"}"#),
        event(
            "contentBlockDelta",
            r#"{"contentBlockIndex":0,"delta":{"text":"ok"}}"#,
        ),
        event("contentBlockStop", r#"{"contentBlockIndex":0}"#),
        event("messageStop", r#"{"stopReason":"end_turn"}"#),
        event(
            "metadata",
            r#"{"usage":{"inputTokens":1,"outputTokens":1}}"#,
        ),
    ]
    .concat();
    Reply::bytes("application/vnd.amazon.eventstream", body)
}

fn request() -> ChatRequest {
    ChatRequest::new(MODEL, vec![ChatMessage::text("user", "hello")])
}

#[test]
fn the_remote_links_come_after_env_keys_and_the_shared_file() {
    let (_, source) = BedrockAuth::from_environment(
        None,
        &env(&[
            ("AWS_ACCESS_KEY_ID", "AK"),
            ("AWS_SECRET_ACCESS_KEY", "SK"),
            ("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI", "/r"),
        ]),
    )
    .unwrap();
    assert!(source.contains("AWS_ACCESS_KEY_ID"), "{source}");

    let dir = std::env::temp_dir().join(format!("saya-bedrock-remote-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("credentials");
    fs::write(
        &file,
        "[default]\naws_access_key_id=AK\naws_secret_access_key=SK\n",
    )
    .unwrap();
    let got = BedrockAuth::from_environment(
        None,
        &env(&[
            ("AWS_SHARED_CREDENTIALS_FILE", file.to_str().unwrap()),
            ("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI", "/r"),
        ]),
    );
    let _ = fs::remove_dir_all(&dir);
    assert!(got.unwrap().1.contains("profile [default]"));
}

#[test]
fn the_chain_ends_at_the_container_endpoint_then_instance_metadata() {
    let (_, source) = BedrockAuth::from_environment(
        None,
        &env(&[HOME, ("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI", "/r")]),
    )
    .unwrap();
    assert_eq!(source, "container endpoint");
    let (_, source) = BedrockAuth::from_environment(None, &env(&[HOME])).unwrap();
    assert_eq!(source, "instance metadata");
}

#[test]
fn disabling_instance_metadata_restores_the_not_found_error_with_its_workaround() {
    let error =
        BedrockAuth::from_environment(None, &env(&[HOME, ("AWS_EC2_METADATA_DISABLED", "true")]))
            .expect_err("nothing configured")
            .to_string();
    assert!(error.contains("no AWS credentials"), "{error}");
    assert!(
        error.contains("aws configure export-credentials"),
        "{error}"
    );
}

#[test]
fn building_the_chain_and_asking_doctor_contact_no_endpoint() {
    let creds = serve(vec![Reply::json(200, &creds_json("AK", &expiry(3600)))]);
    let pairs = [
        HOME,
        (
            "AWS_CONTAINER_CREDENTIALS_FULL_URI",
            &format!("{}/c", creds.url()),
        ),
    ];
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (*k, *v)).collect();
    BedrockAuth::from_environment(None, &env(&pairs)).unwrap();
    let source = bedrock_credential_source(None, &env(&pairs)).unwrap();
    assert!(source.starts_with("container endpoint"), "{source}");
    assert!(source.contains("not contacted"), "{source}");
    assert!(creds.requests().is_empty());
}

#[tokio::test]
async fn a_request_is_signed_with_container_credentials_fetched_once_and_cached() {
    let creds = serve(vec![
        Reply::json(200, &creds_json("AKCONT", &expiry(3600))),
        Reply::json(200, &creds_json("AKOTHER", &expiry(3600))),
    ]);
    let url = format!("{}/c", creds.url());
    let (auth, _) = BedrockAuth::from_environment(
        None,
        &env(&[HOME, ("AWS_CONTAINER_CREDENTIALS_FULL_URI", &url)]),
    )
    .unwrap();
    let bedrock = serve(vec![answer(), answer()]);
    let settings = ProviderSettings::new(MODEL, Some(bedrock.url()));
    let provider = BedrockProvider::new(settings, "us-east-1", auth).unwrap();
    provider.complete(request()).await.unwrap();
    provider.complete(request()).await.unwrap();
    assert_eq!(creds.requests().len(), 1);
    let seen = bedrock.requests();
    for sent in &seen {
        let authorization = header(sent, "authorization").unwrap();
        assert!(
            authorization.contains("Credential=AKCONT/"),
            "{authorization}"
        );
        assert_eq!(
            header(sent, "x-amz-security-token").as_deref(),
            Some("TOK-AKCONT")
        );
        assert!(!sent.contains(SECRET));
    }
}

#[tokio::test]
async fn a_credential_fetch_failure_sends_nothing_to_bedrock_and_leaks_nothing() {
    let creds = serve(vec![Reply::json(500, &format!("{{\"x\":\"{SECRET}\"}}"))]);
    let url = format!("{}/c", creds.url());
    let (auth, _) = BedrockAuth::from_environment(
        None,
        &env(&[HOME, ("AWS_CONTAINER_CREDENTIALS_FULL_URI", &url)]),
    )
    .unwrap();
    let bedrock = serve(vec![answer()]);
    let settings = ProviderSettings::new(MODEL, Some(bedrock.url()))
        .with_retry_delays(vec![Duration::from_millis(1)]);
    let provider = BedrockProvider::new(settings, "us-east-1", auth).unwrap();
    let error = provider.complete(request()).await.unwrap_err();
    drop(creds.requests());
    let text = format!("{error} {error:?}");
    assert!(
        text.contains("container endpoint") && text.contains("500"),
        "{text}"
    );
    assert!(!text.contains(SECRET), "{text}");
    assert!(bedrock.requests().is_empty());
}
