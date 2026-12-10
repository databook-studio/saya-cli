use super::{
    aws_sigv4::{SigV4Keys, SigV4Request, sign},
    bedrock_auth::{BedrockAuth, bedrock_credential_source},
};
use std::collections::HashMap;

const URL: &str =
    "https://bedrock-runtime.us-east-1.amazonaws.com/model/amazon.nova-lite-v1%3A0/converse-stream";
const BODY: &[u8] = br#"{"messages":[]}"#;
const DATE: &str = "20261209T101500Z";

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |key| map.get(key).cloned()
}

fn request(auth: &BedrockAuth, url: &str, date: &str) -> reqwest::Request {
    let url = reqwest::Url::parse(url).unwrap();
    let builder = reqwest::Client::new().post(url.clone()).body(BODY.to_vec());
    auth.apply(builder, &url, "us-east-1", BODY, date)
        .build()
        .unwrap()
}

fn header<'a>(request: &'a reqwest::Request, name: &str) -> Option<&'a str> {
    request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
}

#[test]
fn keys_sign_with_sigv4_over_host_date_and_content_type() {
    let auth = BedrockAuth::keys("AKIDEXAMPLE", "wJalrSECRET", None).unwrap();
    let sent = request(&auth, URL, DATE);
    let expected = sign(
        &SigV4Keys::new("AKIDEXAMPLE", "wJalrSECRET", None),
        &SigV4Request {
            method: "POST",
            path: "/model/amazon.nova-lite-v1%3A0/converse-stream",
            query: "",
            host: "bedrock-runtime.us-east-1.amazonaws.com",
            content_type: Some("application/json"),
            body: BODY,
            region: "us-east-1",
            service: "bedrock",
            amz_date: DATE,
            sign_content_sha256: false,
        },
    );
    assert_eq!(
        header(&sent, "authorization"),
        Some(expected.authorization.as_str())
    );
    assert_eq!(header(&sent, "x-amz-date"), Some(DATE));
    assert_eq!(header(&sent, "content-type"), Some("application/json"));
    assert!(header(&sent, "x-amz-security-token").is_none());
    assert!(expected.authorization.starts_with(
        "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20261209/us-east-1/bedrock/aws4_request, \
         SignedHeaders=content-type;host;x-amz-date, Signature="
    ));
}

#[test]
fn a_session_token_is_sent_and_signed() {
    let auth = BedrockAuth::keys("AK", "SK", Some("TOKEN".into())).unwrap();
    let sent = request(&auth, URL, DATE);
    assert_eq!(header(&sent, "x-amz-security-token"), Some("TOKEN"));
    assert!(
        header(&sent, "authorization")
            .unwrap()
            .contains("SignedHeaders=content-type;host;x-amz-date;x-amz-security-token")
    );
}

#[test]
fn a_non_default_port_is_part_of_the_signed_host() {
    let auth = BedrockAuth::keys("AK", "SK", None).unwrap();
    let local = request(&auth, "http://127.0.0.1:4566/model/m/converse-stream", DATE);
    let expected = sign(
        &SigV4Keys::new("AK", "SK", None),
        &SigV4Request {
            method: "POST",
            path: "/model/m/converse-stream",
            query: "",
            host: "127.0.0.1:4566",
            content_type: Some("application/json"),
            body: BODY,
            region: "us-east-1",
            service: "bedrock",
            amz_date: DATE,
            sign_content_sha256: false,
        },
    );
    assert_eq!(
        header(&local, "authorization"),
        Some(expected.authorization.as_str())
    );
}

#[test]
fn each_date_gives_a_fresh_signature() {
    let auth = BedrockAuth::keys("AK", "SK", None).unwrap();
    let first = request(&auth, URL, "20261209T101500Z");
    let second = request(&auth, URL, "20261209T101501Z");
    assert_ne!(
        header(&first, "authorization"),
        header(&second, "authorization")
    );
    assert_eq!(header(&second, "x-amz-date"), Some("20261209T101501Z"));
}

#[test]
fn a_bearer_key_is_sent_unsigned() {
    let auth = BedrockAuth::bearer("ABSK-token").unwrap();
    let sent = request(&auth, URL, DATE);
    assert_eq!(header(&sent, "authorization"), Some("Bearer ABSK-token"));
    assert!(header(&sent, "x-amz-date").is_none());
    assert!(sent.headers().get("authorization").unwrap().is_sensitive());
}

#[test]
fn unusable_credentials_are_refused_without_echoing_them() {
    for bad in ["", "a\nb", "tab\there", "nul\0"] {
        let error = BedrockAuth::bearer(bad).expect_err("refused").to_string();
        assert!(!error.contains(bad) || bad.is_empty(), "{error:?}");
        assert!(BedrockAuth::keys("AK", bad, None).is_err(), "{bad:?}");
        assert!(BedrockAuth::keys(bad, "SK", None).is_err(), "{bad:?}");
        assert!(
            BedrockAuth::keys("AK", "SK", Some(bad.into())).is_err(),
            "{bad:?}"
        );
    }
}

#[test]
fn debug_shows_no_credential() {
    let keys = BedrockAuth::keys("AKIDSHOWN", "SECRET-VALUE", Some("TOKEN-VALUE".into())).unwrap();
    let bearer = BedrockAuth::bearer("BEARER-VALUE").unwrap();
    let shown = format!("{keys:?} {bearer:?}");
    for value in ["SECRET-VALUE", "TOKEN-VALUE", "BEARER-VALUE"] {
        assert!(!shown.contains(value), "{shown}");
    }
}

#[test]
fn the_chain_names_its_source_and_never_a_value() {
    let (auth, source) = BedrockAuth::from_environment(
        None,
        &env(&[
            ("AWS_ACCESS_KEY_ID", "AKENV"),
            ("AWS_SECRET_ACCESS_KEY", "SECRETENV"),
        ]),
    )
    .unwrap();
    assert!(source.contains("AWS_ACCESS_KEY_ID"), "{source}");
    assert!(!source.contains("SECRETENV") && !format!("{auth:?}").contains("SECRETENV"));
    let (_, source) =
        BedrockAuth::from_environment(None, &env(&[("AWS_BEARER_TOKEN_BEDROCK", "ABSK-x")]))
            .unwrap();
    assert!(source.contains("AWS_BEARER_TOKEN_BEDROCK") && !source.contains("ABSK-x"));
}

#[test]
fn a_missing_chain_names_the_workaround_for_sso_and_assume_role() {
    let error = BedrockAuth::from_environment(
        None,
        &env(&[
            ("HOME", "/nonexistent-home"),
            ("AWS_EC2_METADATA_DISABLED", "true"),
        ]),
    )
    .expect_err("nothing configured")
    .to_string();
    assert!(
        error.contains("aws configure export-credentials"),
        "{error}"
    );
}

#[test]
fn the_doctor_source_names_where_without_a_value() {
    let source = bedrock_credential_source(
        None,
        &env(&[
            ("AWS_ACCESS_KEY_ID", "AKENV"),
            ("AWS_SECRET_ACCESS_KEY", "SECRETENV"),
        ]),
    )
    .unwrap();
    assert!(source.contains("AWS_ACCESS_KEY_ID") && !source.contains("SECRETENV"));
    let failure = bedrock_credential_source(
        None,
        &env(&[
            ("HOME", "/nonexistent-home"),
            ("AWS_EC2_METADATA_DISABLED", "true"),
        ]),
    )
    .unwrap_err();
    assert!(failure.contains("no AWS credentials"), "{failure}");
}
