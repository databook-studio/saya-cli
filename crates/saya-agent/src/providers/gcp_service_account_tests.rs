//! The service-account grant: the signed assertion checked against the test
//! key's public half, the form the token endpoint receives, the cache, and
//! every refusal, against a loopback token server.

use super::{
    GoogleCredentials, GoogleServiceAccount,
    auth::{TokenCache, TokenSource},
    entra::MAX_TOKEN_RESPONSE_BYTES,
    gcp_service_account::cache_lifetime,
    loopback::{Reply, header, request_line, serve},
};
use crate::ProviderError;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaKeyPair, UnparsedPublicKey};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

/// A key generated once for these tests; it protects nothing.
pub(super) const TEST_KEY_PEM: &str =
    include_str!("../../tests/fixtures/test_only_rsa_2048_pkcs8_pem.txt");
pub(super) const EMAIL: &str = "agent@proj.iam.test";
const GRANT: &str = "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer";

pub(super) fn key_der() -> Vec<u8> {
    let body: String = TEST_KEY_PEM
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect();
    base64::engine::general_purpose::STANDARD
        .decode(body)
        .unwrap()
}

pub(super) fn file_with(token_uri: &str, key: &str) -> String {
    json!({
        "type": "service_account", "client_email": EMAIL, "private_key": key,
        "private_key_id": "kid-7", "token_uri": token_uri, "quota_project_id": "q",
    })
    .to_string()
}

pub(super) fn token_body(token: &str, expires: u64) -> String {
    json!({"token_type": "Bearer", "expires_in": expires, "access_token": token}).to_string()
}

pub(super) fn source(uri: &str) -> GoogleServiceAccount {
    GoogleServiceAccount::from_json(file_with(uri, TEST_KEY_PEM).as_bytes(), None).unwrap()
}

pub(super) fn config_error<T>(result: Result<T, ProviderError>) -> String {
    match result {
        Err(ProviderError::Configuration(text)) => text,
        Err(other) => panic!("expected a configuration error, got {other:?}"),
        Ok(_) => panic!("expected a configuration error"),
    }
}

pub(super) fn form_body(request: &str) -> &str {
    request.split("\r\n\r\n").nth(1).unwrap()
}

#[tokio::test]
async fn the_exchange_posts_a_jwt_bearer_grant_signed_with_the_key() {
    let server = serve(vec![Reply::json(200, &token_body("tok-1", 3599))]);
    let account = source(&format!("{}/oauth2/token", server.url()));
    assert!(account.fetch().await.is_ok());
    let seen = server.requests();
    assert_eq!(request_line(&seen[0]), "POST /oauth2/token HTTP/1.1");
    assert_eq!(
        header(&seen[0], "content-type").as_deref(),
        Some("application/x-www-form-urlencoded")
    );
    let (grant, assertion) = form_body(&seen[0]).split_once("&assertion=").unwrap();
    assert_eq!(grant, GRANT);
    let parts: Vec<&str> = assertion.split('.').collect();
    assert_eq!(parts.len(), 3, "{assertion}");
    let decode = |part: &str| -> Value {
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).unwrap()).unwrap()
    };
    assert_eq!(
        decode(parts[0]),
        json!({"alg": "RS256", "typ": "JWT", "kid": "kid-7"})
    );
    let claims = decode(parts[1]);
    assert_eq!(claims["iss"], EMAIL);
    assert_eq!(claims["sub"], EMAIL);
    assert_eq!(
        claims["aud"],
        format!("{}/oauth2/token", seen_host(&seen[0]))
    );
    assert_eq!(
        claims["scope"],
        "https://www.googleapis.com/auth/cloud-platform"
    );
    let (iat, exp) = (
        claims["iat"].as_u64().unwrap(),
        claims["exp"].as_u64().unwrap(),
    );
    assert_eq!(exp - iat, 3600);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(iat.abs_diff(now) < 600, "iat {iat} now {now}");
    let pair = RsaKeyPair::from_pkcs8(&key_der()).unwrap();
    let public = UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, pair.public().as_ref());
    let signature = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
    let signed = format!("{}.{}", parts[0], parts[1]);
    assert!(public.verify(signed.as_bytes(), &signature).is_ok());
    assert!(
        public.verify(b"another message", &signature).is_err(),
        "the signature covers the assertion"
    );
}

fn seen_host(request: &str) -> String {
    format!("http://{}", header(request, "host").unwrap())
}

#[test]
fn credentials_dispatch_on_type_and_state_the_quota_project() {
    let file = file_with("http://127.0.0.1:9/token", TEST_KEY_PEM);
    let credentials = GoogleCredentials::from_json(file.as_bytes(), None).unwrap();
    assert!(matches!(credentials, GoogleCredentials::ServiceAccount(_)));
    assert_eq!(credentials.quota_project(), Some("q"));
    let bare = file.replace(",\"quota_project_id\":\"q\"", "");
    let bare = GoogleCredentials::from_json(bare.as_bytes(), None).unwrap();
    assert_eq!(bare.quota_project(), None);
    let user = "{\"type\":\"authorized_user\",\"client_id\":\"c\",\"client_secret\":\"s\",\
                \"refresh_token\":\"r\"}";
    let user = GoogleCredentials::from_json(user.as_bytes(), None).unwrap();
    assert!(matches!(user, GoogleCredentials::AuthorizedUser(_)));
    let other = config_error(GoogleCredentials::from_json(b"{\"type\":\"x\"}", None));
    assert!(other.contains("service_account"), "{other}");
}

#[tokio::test]
async fn refusals_and_bad_replies_are_classified_and_carry_no_value() {
    let cases: [(u16, &str, bool); 5] = [
        (400, "{\"error\":\"invalid_grant\"}", false),
        (401, "{}", false),
        (429, "{}", true),
        (503, "{}", true),
        (404, "{}", false),
    ];
    for (status, body, transient) in cases {
        let server = serve(vec![Reply::json(status, body)]);
        let error = source(&format!("{}/token", server.url()))
            .fetch()
            .await
            .unwrap_err();
        let seen = server.requests();
        let assertion = form_body(&seen[0]).split_once("&assertion=").unwrap().1;
        let text = format!("{error} {error:?}");
        assert!(
            !text.contains(assertion) && !text.contains("invalid_grant"),
            "{text}"
        );
        assert_eq!(
            matches!(error, ProviderError::Unavailable(_)),
            transient,
            "{status}"
        );
    }
    for body in [
        token_body("", 3599),
        token_body("t", 0),
        "{\"token_type\":\"MAC\",\"expires_in\":9,\"access_token\":\"t\"}".to_owned(),
        "not json".to_owned(),
    ] {
        let server = serve(vec![Reply::json(200, &body)]);
        let result = source(&format!("{}/token", server.url())).fetch().await;
        assert!(
            matches!(result, Err(ProviderError::InvalidResponse)),
            "{body}"
        );
        let _ = server.requests();
    }
}

#[tokio::test]
async fn an_oversized_reply_is_cut_a_silent_server_times_out_and_a_redirect_is_not_followed() {
    let padding = "a".repeat(MAX_TOKEN_RESPONSE_BYTES);
    let body = format!(
        "{{\"pad\":\"{padding}\",\"token_type\":\"Bearer\",\"expires_in\":9,\"access_token\":\"t\"}}"
    );
    let server = serve(vec![Reply::json(200, &body)]);
    let result = source(&format!("{}/token", server.url())).fetch().await;
    assert!(
        matches!(result, Err(ProviderError::Request(_))),
        "{result:?}"
    );
    let _ = server.requests();

    let server = serve(vec![Reply::json(200, "{}").delayed(Duration::from_secs(1))]);
    let file = file_with(&format!("{}/token", server.url()), TEST_KEY_PEM);
    let slow =
        GoogleServiceAccount::with_timeout(file.as_bytes(), None, Duration::from_millis(100))
            .unwrap();
    assert!(matches!(
        slow.fetch().await,
        Err(ProviderError::Unavailable(_))
    ));
    let _ = server.requests();

    let server = serve(vec![Reply::json(307, "{}"), Reply::json(200, "{}")]);
    let result = source(&format!("{}/token", server.url())).fetch().await;
    assert!(result.is_err());
    assert_eq!(
        server.requests().len(),
        1,
        "the assertion is never replayed"
    );
}

#[tokio::test]
async fn a_token_is_cached_until_five_minutes_before_expiry_and_refreshed_one_at_a_time() {
    assert_eq!(cache_lifetime(3600), Duration::from_secs(3600 - 240));
    assert_eq!(cache_lifetime(100), Duration::from_secs(1));

    let server = serve(vec![Reply::json(200, &token_body("tok-1", 3600))]);
    let cache = Arc::new(TokenCache::new(Arc::new(source(&format!(
        "{}/token",
        server.url()
    )))));
    let (a, b) = tokio::join!(cache.get(), cache.get());
    assert!(a.is_ok() && b.is_ok());
    assert!(cache.get().await.is_ok());
    assert_eq!(
        server.requests().len(),
        1,
        "one fetch serves all three callers"
    );

    let server = serve(vec![
        Reply::json(200, &token_body("tok-1", 300)),
        Reply::json(200, &token_body("tok-2", 300)),
    ]);
    let cache = TokenCache::new(Arc::new(source(&format!("{}/token", server.url()))));
    assert!(cache.get().await.is_ok());
    assert!(cache.get().await.is_ok());
    assert_eq!(
        server.requests().len(),
        2,
        "a token inside the margin is renewed"
    );
}

#[test]
fn a_source_prints_no_key_or_email_secret() {
    let account = source("http://127.0.0.1:9/token");
    let text = format!("{account:?}");
    assert_eq!(text, "GoogleServiceAccount(<redacted>)");
}
