//! What a service-account key file is refused for: a token URI that is not
//! https or loopback, and a key or file that is unusable, without a key byte in
//! the message.

use super::{
    GoogleServiceAccount,
    gcp_service_account_tests::{EMAIL, TEST_KEY_PEM, config_error, file_with, key_der},
};
use serde_json::json;

#[test]
fn only_https_or_loopback_http_token_uris_are_accepted() {
    for uri in [
        "https://oauth2.googleapis.com/token",
        "http://127.0.0.1:8080/token",
        "http://localhost:8080/token",
        "http://[::1]:8080/token",
    ] {
        let file = file_with(uri, TEST_KEY_PEM);
        assert!(
            GoogleServiceAccount::from_json(file.as_bytes(), None).is_ok(),
            "{uri}"
        );
    }
    for uri in [
        "http://oauth2.googleapis.com/token",
        "http://127.0.0.1.example.test/token",
        "http://10.0.0.1/token",
        "ftp://127.0.0.1/token",
        "https://user:pw@oauth2.googleapis.com/token",
        "not a url",
    ] {
        let file = file_with(uri, TEST_KEY_PEM);
        let text = config_error(GoogleServiceAccount::from_json(file.as_bytes(), None));
        assert!(text.contains("token_uri"), "{uri}: {text}");
        assert!(!text.contains("pw"), "{text}");
    }
}

#[test]
fn a_bad_key_or_file_is_refused_without_naming_any_key_bytes() {
    let der = key_der();
    let real_body: String = TEST_KEY_PEM
        .lines()
        .filter(|l| !l.starts_with("-----"))
        .collect();
    let garbage = "QUFBQUJCQkJDQ0NDRERERA==QUFBQUJCQkJDQ0NDRERERA==";
    let frame =
        |body: &str| format!("-----BEGIN PRIVATE KEY-----\n{body}\n-----END PRIVATE KEY-----\n");
    let truncated = frame(&real_body[..real_body.len() / 2]);
    let pkcs1 = TEST_KEY_PEM.replace("BEGIN PRIVATE KEY", "BEGIN RSA PRIVATE KEY");
    let cases = [
        frame(garbage),
        truncated,
        pkcs1,
        "not a pem at all".to_owned(),
        frame("!!!notbase64!!!"),
        String::new(),
    ];
    for key in cases {
        let file = file_with("http://127.0.0.1:9/token", &key);
        let text = config_error(GoogleServiceAccount::from_json(file.as_bytes(), None));
        assert!(text.contains("private_key"), "{text}");
        for secret in [
            garbage,
            "!!!notbase64!!!",
            &real_body[40..80],
            &real_body[..30],
        ] {
            assert!(!text.contains(secret), "{text}");
        }
        assert!(!text.contains(&format!("{:?}", &der[..8])), "{text}");
    }
    for case in [
        "not json".to_owned(),
        json!({"type": "service_account", "private_key": TEST_KEY_PEM}).to_string(),
        json!({"type": "service_account", "client_email": EMAIL}).to_string(),
        json!({"type": "service_account", "client_email": "", "private_key": TEST_KEY_PEM})
            .to_string(),
    ] {
        let text = config_error(GoogleServiceAccount::from_json(case.as_bytes(), None));
        assert!(!text.contains(&real_body[..30]), "{text}");
    }
}
