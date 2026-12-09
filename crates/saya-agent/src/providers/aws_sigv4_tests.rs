//! SigV4 against AWS's published test-suite cases (transcribed under
//! `tests/fixtures/sigv4/`), the documented key derivation, and a
//! Bedrock-shaped request whose expected signature comes from an
//! independent implementation of the specification.

use super::aws_sigv4::{SigV4Keys, SigV4Request, derive_signing_key, sign};
use serde_json::Value;

const SUITE: &str = include_str!("../../tests/fixtures/sigv4/aws-sig-v4-test-suite.json");

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn suite() -> Value {
    serde_json::from_str(SUITE).expect("fixture parses")
}

#[test]
fn published_suite_cases_match() {
    let suite = suite();
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_owned();
    let (access, secret) = (text(&suite, "access_key"), text(&suite, "secret_key"));
    let keys = SigV4Keys::new(&access, &secret, None);
    let cases = suite["cases"].as_array().expect("cases");
    assert!(cases.len() >= 4);
    for case in cases {
        let (path, query) = (text(case, "path"), text(case, "query"));
        let body = text(case, "body");
        let content_type = case["content_type"].as_str();
        let request = SigV4Request {
            method: &text(case, "method"),
            path: &path,
            query: &query,
            host: &text(&suite, "host"),
            content_type,
            body: body.as_bytes(),
            region: &text(&suite, "region"),
            service: &text(&suite, "service"),
            amz_date: &text(&suite, "amz_date"),
            sign_content_sha256: false,
        };
        let signed = sign(&keys, &request);
        let expected = format!(
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, \
             SignedHeaders={}, Signature={}",
            text(case, "signed_headers"),
            text(case, "signature")
        );
        assert_eq!(
            signed.authorization,
            expected,
            "case {}",
            text(case, "name")
        );
        assert_eq!(signed.content_sha256, None);
        assert_eq!(signed.security_token, None);
    }
}

#[test]
fn signing_key_matches_documented_example() {
    let suite = suite();
    let ex = &suite["signing_key_example"];
    let key = derive_signing_key(
        ex["secret_key"].as_str().unwrap_or_default(),
        ex["date"].as_str().unwrap_or_default(),
        ex["region"].as_str().unwrap_or_default(),
        ex["service"].as_str().unwrap_or_default(),
    );
    assert_eq!(
        hex(&key),
        ex["derived_key_hex"].as_str().unwrap_or_default()
    );
}

const BODY: &str = r#"{"messages":[{"role":"user","content":[{"text":"hi"}]}]}"#;

fn bedrock<'a>(path: &'a str, sha: bool) -> SigV4Request<'a> {
    SigV4Request {
        method: "POST",
        path,
        query: "",
        host: "bedrock-runtime.us-east-1.amazonaws.com",
        content_type: Some("application/json"),
        body: BODY.as_bytes(),
        region: "us-east-1",
        service: "bedrock",
        amz_date: "20261209T101500Z",
        sign_content_sha256: sha,
    }
}

#[test]
fn bedrock_request_with_session_token_double_encodes_model_path() {
    let keys = SigV4Keys::new(
        "AKIDEXAMPLE",
        "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
        Some("TOKENEXAMPLE"),
    );
    let wire = "/model/anthropic.claude-3-5-sonnet-20241022-v2%3A0/converse-stream";
    let signed = sign(&keys, &bedrock(wire, true));
    assert_eq!(
        signed.authorization,
        "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20261209/us-east-1/bedrock/aws4_request, \
         SignedHeaders=content-type;host;x-amz-content-sha256;x-amz-date;x-amz-security-token, \
         Signature=341e81b475d544c15acbe458be1bc9a1d1eefc67b97a496fa6dd24448483339a"
    );
    assert_eq!(signed.amz_date, "20261209T101500Z");
    assert_eq!(
        signed.content_sha256.as_deref(),
        Some("c3335e07d6e89650bf94cb98664be69f8774dbc3198df221f113db0a59ea14f0")
    );
    assert_eq!(signed.security_token.as_deref(), Some("TOKENEXAMPLE"));
}

#[test]
fn signature_changes_with_body_date_and_token() {
    let keys = SigV4Keys::new("AK", "SECRET", None);
    let base = sign(&keys, &bedrock("/model/m/converse-stream", true)).authorization;
    let mut later = bedrock("/model/m/converse-stream", true);
    later.amz_date = "20261209T101501Z";
    assert_ne!(sign(&keys, &later).authorization, base);
    let mut other = bedrock("/model/m/converse-stream", true);
    other.body = b"{}";
    assert_ne!(sign(&keys, &other).authorization, base);
    let with_token = SigV4Keys::new("AK", "SECRET", Some("T"));
    assert_ne!(
        sign(&with_token, &bedrock("/model/m/converse-stream", true)).authorization,
        base
    );
}

#[test]
fn keys_debug_never_prints_secrets() {
    let keys = SigV4Keys::new("AKIDEXAMPLE", "super-secret-value", Some("session-secret"));
    let shown = format!("{keys:?}");
    assert!(!shown.contains("super-secret-value") && !shown.contains("session-secret"));
}
