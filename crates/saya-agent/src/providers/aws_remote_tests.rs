//! The container credentials endpoint and the shared pieces of the remote
//! chain (selection, bounds, cache), against local fake servers. Timeouts are
//! scaled down and the fake never answers within them by a wide margin.

use super::{
    aws_date::amz_date_from_unix,
    aws_remote::{RemoteCredentials, Timeouts},
    loopback::{Reply, serve},
};
use std::{
    collections::HashMap,
    net::TcpListener,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(super) const SECRET: &str = "SECRET-SENTINEL-7f3a";

pub(super) fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |key| map.get(key).cloned()
}

/// RFC 3339 text for `secs_from_now` seconds from the present.
pub(super) fn expiry(secs_from_now: i64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let at = u64::try_from(i64::try_from(now).unwrap() + secs_from_now).unwrap();
    let d = amz_date_from_unix(at);
    format!(
        "{}-{}-{}T{}:{}:{}Z",
        &d[0..4],
        &d[4..6],
        &d[6..8],
        &d[9..11],
        &d[11..13],
        &d[13..15]
    )
}

pub(super) fn creds_json(access: &str, expiration: &str) -> String {
    format!(
        "{{\"AccessKeyId\":\"{access}\",\"SecretAccessKey\":\"{SECRET}\",\"Token\":\"TOK-{access}\",\"Expiration\":\"{expiration}\"}}"
    )
}

pub(super) const FAST: Timeouts = Timeouts {
    connect: Duration::from_millis(300),
    total: Duration::from_millis(300),
};

pub(super) fn container(url: &str, extra: &[(&str, &str)]) -> RemoteCredentials {
    let mut pairs = vec![("AWS_CONTAINER_CREDENTIALS_FULL_URI", url)];
    pairs.extend_from_slice(extra);
    RemoteCredentials::from_env(&env(&pairs))
        .unwrap()
        .expect("container source")
        .with_timeouts(FAST)
}

/// A listener that accepts connections into its backlog and never answers.
pub(super) fn silent() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    (listener, url)
}

#[tokio::test]
async fn a_malformed_response_is_an_error_naming_the_source_and_never_its_text() {
    let bodies = [
        format!("not json {SECRET}"),
        format!("{{\"AccessKeyId\":\"A\",\"SecretAccessKey\":\"{SECRET}\",\"Token\":\"T\"}}"),
        format!(
            "{{\"SecretAccessKey\":\"{SECRET}\",\"Expiration\":\"{}\"}}",
            expiry(3600)
        ),
        creds_json("AK", "tomorrow-ish"),
        "[]".to_owned(),
    ];
    for body in bodies {
        let server = serve(vec![Reply::json(200, &body)]);
        let error = container(&format!("{}/c", server.url()), &[])
            .keys()
            .await
            .err()
            .expect("must fail");
        drop(server.requests());
        let text = format!("{error} {error:?}");
        assert!(text.contains("container endpoint"), "{text}");
        assert!(!text.contains(SECRET), "{text}");
    }
}

#[tokio::test]
async fn a_failing_status_is_an_error_naming_the_source_and_status() {
    let server = serve(vec![Reply::json(500, &format!("{{\"x\":\"{SECRET}\"}}"))]);
    let error = container(&format!("{}/c", server.url()), &[])
        .keys()
        .await
        .err()
        .unwrap();
    drop(server.requests());
    let text = error.to_string();
    assert!(
        text.contains("container endpoint") && text.contains("500"),
        "{text}"
    );
    assert!(!text.contains(SECRET), "{text}");
}

#[tokio::test]
async fn a_response_over_the_byte_cap_is_refused() {
    let big = format!("{{\"pad\":\"{}\"}}", "a".repeat(64 * 1024));
    let server = serve(vec![Reply::json(200, &big)]);
    let error = container(&format!("{}/c", server.url()), &[])
        .keys()
        .await
        .err()
        .unwrap();
    drop(server.requests());
    assert!(error.to_string().contains("larger than"), "{error}");
}

#[tokio::test]
async fn a_silent_endpoint_times_out_within_the_bound() {
    let (_listener, url) = silent();
    let started = Instant::now();
    let error = container(&format!("{url}/c"), &[])
        .keys()
        .await
        .err()
        .unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    assert!(error.to_string().contains("timed out"), "{error}");
    assert!(error.to_string().contains("container endpoint"), "{error}");
}

#[tokio::test]
async fn credentials_are_cached_until_five_minutes_before_expiry() {
    let server = serve(vec![
        Reply::json(200, &creds_json("AK1", &expiry(3600))),
        Reply::json(200, &creds_json("AK2", &expiry(3600))),
    ]);
    let source = container(&format!("{}/c", server.url()), &[]);
    assert_eq!(source.keys().await.unwrap().access_key, "AK1");
    assert_eq!(source.keys().await.unwrap().access_key, "AK1");
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test]
async fn credentials_inside_the_refresh_window_or_expired_are_fetched_again() {
    let server = serve(vec![
        Reply::json(200, &creds_json("AK1", &expiry(120))),
        Reply::json(200, &creds_json("AK2", &expiry(-3600))),
        Reply::json(200, &creds_json("AK3", &expiry(3600))),
    ]);
    let source = container(&format!("{}/c", server.url()), &[]);
    let got = [
        source.keys().await.unwrap().access_key,
        source.keys().await.unwrap().access_key,
        source.keys().await.unwrap().access_key,
        source.keys().await.unwrap().access_key,
    ];
    assert_eq!(got, ["AK1", "AK2", "AK3", "AK3"]);
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn selection_prefers_the_container_and_honours_the_disabled_flag() {
    let pick = |pairs: &[(&str, &str)]| {
        RemoteCredentials::from_env(&env(pairs))
            .unwrap()
            .map(|s| s.source_name())
    };
    assert_eq!(pick(&[]), Some("instance metadata"));
    assert_eq!(
        pick(&[("AWS_EC2_METADATA_DISABLED", "false")]),
        Some("instance metadata")
    );
    assert_eq!(pick(&[("AWS_EC2_METADATA_DISABLED", "true")]), None);
    assert_eq!(pick(&[("AWS_EC2_METADATA_DISABLED", "TRUE")]), None);
    assert_eq!(
        pick(&[
            ("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI", "/r"),
            ("AWS_EC2_METADATA_DISABLED", "true"),
        ]),
        Some("container endpoint")
    );
    assert_eq!(
        pick(&[("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI", "/r")]),
        Some("container endpoint")
    );
}

#[test]
fn debug_output_shows_no_endpoint_or_token() {
    let source = container(
        "http://127.0.0.1:1/c",
        &[("AWS_CONTAINER_AUTHORIZATION_TOKEN", "tok-secret-9")],
    );
    let text = format!("{source:?}");
    assert!(
        !text.contains("tok-secret-9") && !text.contains("127.0.0.1"),
        "{text}"
    );
}
