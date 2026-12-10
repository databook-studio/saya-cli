//! Vertex AI with a service-account key file: the signed exchange against a
//! loopback token endpoint and the refusal of an unusable key.

use super::{
    cloud_tests::serve,
    vertex_tests::{REPLY, Scratch, TOKEN, env_of, error_of, send, vertex},
};

/// A key generated once for these tests; it protects nothing.
const TEST_KEY_PEM: &str = include_str!("../../tests/fixtures/test_only_rsa_2048_pkcs8_pem.txt");

fn service_account(token_uri: &str, key: &str) -> String {
    serde_json::json!({
        "type": "service_account", "client_email": "agent@proj.iam.test",
        "private_key": key, "token_uri": token_uri, "quota_project_id": "sa-billing",
    })
    .to_string()
}

#[tokio::test]
async fn a_service_account_key_is_exchanged_and_its_quota_project_is_sent() {
    let scratch = Scratch::new();
    let (authority, tokens) = serve(vec![(200, TOKEN)]);
    let file = scratch.write(
        "sa.json",
        &service_account(&format!("{authority}/token"), TEST_KEY_PEM),
    );
    let (root, api) = serve(vec![(200, REPLY)]);
    let ai = vertex(&root, "");
    let env = env_of(&[("GOOGLE_APPLICATION_CREDENTIALS", file.to_str().unwrap())]);
    send(&ai, &[], &env).await;
    let token_request = tokens.join().unwrap();
    assert!(
        token_request[0].contains("jwt-bearer") && token_request[0].contains("assertion="),
        "{}",
        token_request[0]
    );
    let seen = api.join().unwrap();
    assert!(
        seen[0].contains("authorization: bearer minted-token-1"),
        "{}",
        seen[0]
    );
    assert!(
        seen[0].contains("x-goog-user-project: sa-billing"),
        "{}",
        seen[0]
    );
}

#[test]
fn a_bad_service_account_key_is_refused_without_naming_it() {
    let scratch = Scratch::new();
    let file = scratch.write(
        "sa.json",
        &service_account("https://oauth2.googleapis.com/token", "csecret-not-a-key"),
    );
    let ai = vertex("http://127.0.0.1:9", "");
    let error = error_of(
        &ai,
        &[],
        &env_of(&[("GOOGLE_APPLICATION_CREDENTIALS", file.to_str().unwrap())]),
    );
    assert!(error.contains("private_key"), "{error}");
    assert!(
        !error.contains("csecret-not-a-key") && !error.contains("not supported"),
        "{error}"
    );
}
