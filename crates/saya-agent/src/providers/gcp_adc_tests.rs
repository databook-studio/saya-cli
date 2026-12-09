//! Application Default Credentials: the file parser, the bounded file read and
//! the refresh-token grant against a loopback token endpoint.

use super::{
    GoogleAuthorizedUser,
    auth::{AccessToken, TokenSource},
    entra::MAX_TOKEN_RESPONSE_BYTES,
    gcp_adc::MAX_ADC_FILE_BYTES,
    loopback::{Reply, header, request_line, serve},
};
use crate::ProviderError;
use std::{
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A scratch directory, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "saya-gcp-adc-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const REFRESH: &str = "refresh-token-0042";
const CLIENT_SECRET: &str = "client-secret-0042";

fn adc(kind: &str) -> String {
    format!(
        "{{\"type\":\"{kind}\",\"client_id\":\"cid.apps.test\",\"client_secret\":\"{CLIENT_SECRET}\",\
         \"refresh_token\":\"{REFRESH}\",\"quota_project_id\":\"q\"}}"
    )
}

fn token_body(token: &str, expires: &str) -> String {
    format!("{{\"token_type\":\"Bearer\",\"expires_in\":{expires},\"access_token\":\"{token}\"}}")
}

fn source(host: &str) -> GoogleAuthorizedUser {
    GoogleAuthorizedUser::from_json(adc("authorized_user").as_bytes(), Some(host)).unwrap()
}

async fn fetch(replies: Vec<Reply>) -> (Result<AccessToken, ProviderError>, Vec<String>) {
    let server = serve(replies);
    let result = source(&server.url()).fetch().await;
    (result, server.requests())
}

fn config_error(result: Result<GoogleAuthorizedUser, ProviderError>) -> String {
    match result {
        Err(ProviderError::Configuration(text)) => text,
        other => panic!("expected a configuration error, got {other:?}"),
    }
}

#[test]
fn an_authorized_user_file_parses_and_a_service_account_is_refused_clearly() {
    assert!(GoogleAuthorizedUser::from_json(adc("authorized_user").as_bytes(), None).is_ok());
    let text = config_error(GoogleAuthorizedUser::from_json(
        adc("service_account").as_bytes(),
        None,
    ));
    assert!(
        text.contains("not supported in this release")
            && text.contains("ready token")
            && text.contains("gcloud auth application-default login"),
        "{text}"
    );
}

#[test]
fn a_malformed_wrongly_typed_or_incomplete_file_is_a_value_free_configuration_error() {
    let cases = [
        "not json".to_owned(),
        "{}".to_owned(),
        "{\"type\":\"external_account\"}".to_owned(),
        format!(
            "{{\"type\":\"authorized_user\",\"client_id\":\"c\",\"refresh_token\":\"{REFRESH}\"}}"
        ),
        format!(
            "{{\"type\":\"authorized_user\",\"client_id\":\"\",\"client_secret\":\"s\",\"refresh_token\":\"{REFRESH}\"}}"
        ),
    ];
    for case in cases {
        let text = config_error(GoogleAuthorizedUser::from_json(case.as_bytes(), None));
        assert!(
            !text.contains(REFRESH) && !text.contains(CLIENT_SECRET),
            "{text}"
        );
    }
}

#[test]
fn the_file_is_read_with_a_size_bound_and_a_missing_file_names_its_path() {
    let dir = TempDir::new();
    let path = dir.join("adc.json");
    std::fs::write(&path, adc("authorized_user")).unwrap();
    assert!(GoogleAuthorizedUser::from_file(&path, None).is_ok());

    let big = dir.join("big.json");
    let mut file = std::fs::File::create(&big).unwrap();
    file.write_all(&vec![b' '; MAX_ADC_FILE_BYTES + 1]).unwrap();
    let text = config_error(GoogleAuthorizedUser::from_file(&big, None));
    assert!(text.contains("larger than"), "{text}");

    let missing = dir.join("missing.json");
    let text = config_error(GoogleAuthorizedUser::from_file(&missing, None));
    assert!(text.contains("missing.json"), "{text}");
}

#[tokio::test]
async fn the_refresh_is_a_form_post_of_the_refresh_token_grant() {
    let (result, seen) = fetch(vec![Reply::json(200, &token_body("tok-1", "3599"))]).await;
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(request_line(&seen[0]), "POST /token HTTP/1.1");
    assert_eq!(
        header(&seen[0], "content-type").as_deref(),
        Some("application/x-www-form-urlencoded")
    );
    let body = seen[0].split("\r\n\r\n").nth(1).unwrap();
    for field in [
        "grant_type=refresh_token".to_owned(),
        "client_id=cid.apps.test".to_owned(),
        format!("client_secret={CLIENT_SECRET}"),
        format!("refresh_token={REFRESH}"),
    ] {
        assert!(
            body.split('&').any(|part| part == field),
            "{field} in {body}"
        );
    }
}

#[tokio::test]
async fn a_bad_token_response_is_invalid() {
    for body in [
        token_body("tok-1", "0"),
        token_body("tok-1", "\"soon\""),
        token_body("", "3599"),
        token_body("tok\\nbad", "3599"),
        "{\"token_type\":\"Bearer\",\"expires_in\":3599}".to_owned(),
        "{\"token_type\":\"MAC\",\"expires_in\":3599,\"access_token\":\"t\"}".to_owned(),
        "not json".to_owned(),
    ] {
        let (result, _) = fetch(vec![Reply::json(200, &body)]).await;
        assert!(
            matches!(result, Err(ProviderError::InvalidResponse)),
            "{body}: {result:?}"
        );
    }
}

#[tokio::test]
async fn a_refused_refresh_names_the_fix_and_is_not_an_api_rejection() {
    for status in [400, 401] {
        let (result, _) = fetch(vec![Reply::json(status, "{\"error\":\"invalid_grant\"}")]).await;
        let error = result.unwrap_err();
        let text = format!("{error} {error:?}");
        assert!(
            text.contains("gcloud auth application-default login"),
            "{text}"
        );
        assert!(
            !text.contains(REFRESH)
                && !text.contains(CLIENT_SECRET)
                && !text.contains("invalid_grant"),
            "{text}"
        );
        assert!(matches!(error, ProviderError::Request(_)));
        assert!(!format!("{error}").starts_with("HTTP 401"));
    }
}

#[tokio::test]
async fn a_throttled_endpoint_is_transient_and_other_statuses_are_requests() {
    for status in [429, 503] {
        let (result, _) = fetch(vec![Reply::json(status, "{}")]).await;
        assert!(
            matches!(result, Err(ProviderError::Unavailable(_))),
            "{status}"
        );
    }
    let (result, _) = fetch(vec![Reply::json(404, "{}")]).await;
    assert!(matches!(result, Err(ProviderError::Request(_))));
}

#[tokio::test]
async fn an_oversized_response_is_cut_a_silent_endpoint_times_out_and_a_redirect_is_not_followed() {
    let padding = "a".repeat(MAX_TOKEN_RESPONSE_BYTES);
    let body = format!(
        "{{\"pad\":\"{padding}\",\"token_type\":\"Bearer\",\"expires_in\":1,\"access_token\":\"t\"}}"
    );
    let (result, _) = fetch(vec![Reply::json(200, &body)]).await;
    assert!(
        matches!(result, Err(ProviderError::Request(_))),
        "{result:?}"
    );

    let server = serve(vec![Reply::json(200, "{}").delayed(Duration::from_secs(1))]);
    let slow = GoogleAuthorizedUser::with_timeout(
        adc("authorized_user").as_bytes(),
        Some(&server.url()),
        Duration::from_millis(100),
    )
    .unwrap();
    assert!(matches!(
        slow.fetch().await,
        Err(ProviderError::Unavailable(_))
    ));
    let _ = server.requests();

    let (result, seen) = fetch(vec![Reply::json(307, "{}"), Reply::json(200, "{}")]).await;
    assert!(result.is_err());
    assert_eq!(seen.len(), 1, "the refresh token is never replayed");
}

#[test]
fn a_source_prints_no_secret() {
    let source = source("http://127.0.0.1:1");
    let text = format!("{source:?}");
    assert!(
        !text.contains(REFRESH) && !text.contains(CLIENT_SECRET),
        "{text}"
    );
}

#[test]
fn the_file_states_its_quota_project_and_it_is_absent_when_the_file_does_not() {
    assert_eq!(source("http://x").quota_project(), Some("q"));
    let bare = adc("authorized_user").replace(",\"quota_project_id\":\"q\"", "");
    let source = GoogleAuthorizedUser::from_json(bare.as_bytes(), None).unwrap();
    assert_eq!(source.quota_project(), None);
}
