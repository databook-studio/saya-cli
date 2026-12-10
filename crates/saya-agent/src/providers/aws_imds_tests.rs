//! EC2 instance metadata, IMDSv2 only, against local fake servers.

use super::{
    aws_remote::RemoteCredentials,
    aws_remote_tests::{FAST, SECRET, creds_json, env, expiry, silent},
    loopback::{Reply, header, request_line, serve},
};
use std::time::{Duration, Instant};

fn imds(endpoint: &str) -> RemoteCredentials {
    RemoteCredentials::from_env(&env(&[("AWS_EC2_METADATA_SERVICE_ENDPOINT", endpoint)]))
        .unwrap()
        .expect("instance metadata source")
        .with_timeouts(FAST)
}

fn script(creds: &str) -> Vec<Reply> {
    vec![
        Reply::json(200, "TOKEN-v2-abc"),
        Reply::json(200, "role-a\n"),
        Reply::json(200, creds),
    ]
}

fn success(access: &str, expiration: &str) -> String {
    creds_json(access, expiration).replacen('{', "{\"Code\":\"Success\",", 1)
}

#[tokio::test]
async fn the_flow_is_token_put_then_role_list_then_credentials_each_with_the_token() {
    let server = serve(script(&success("AKIMDS", &expiry(3600))));
    let source = imds(&server.url());
    assert_eq!(source.source_name(), "instance metadata");
    let keys = source.keys().await.unwrap();
    assert_eq!(keys.access_key, "AKIMDS");
    assert_eq!(keys.secret_key.expose(), SECRET);
    let seen = server.requests();
    assert_eq!(seen.len(), 3);
    assert_eq!(request_line(&seen[0]), "PUT /latest/api/token HTTP/1.1");
    assert_eq!(
        header(&seen[0], "x-aws-ec2-metadata-token-ttl-seconds").as_deref(),
        Some("21600")
    );
    assert_eq!(
        request_line(&seen[1]),
        "GET /latest/meta-data/iam/security-credentials/ HTTP/1.1"
    );
    assert_eq!(
        request_line(&seen[2]),
        "GET /latest/meta-data/iam/security-credentials/role-a HTTP/1.1"
    );
    for get in &seen[1..] {
        assert_eq!(
            header(get, "x-aws-ec2-metadata-token").as_deref(),
            Some("TOKEN-v2-abc")
        );
    }
}

#[tokio::test]
async fn a_refused_token_request_never_falls_back_to_an_unauthenticated_read() {
    for status in [400, 403, 404, 405, 500] {
        let server = serve(vec![
            Reply::json(status, "{}"),
            Reply::json(200, "role-a\n"),
            Reply::json(200, &success("AK", &expiry(3600))),
        ]);
        let error = imds(&server.url()).keys().await.err().unwrap();
        let seen = server.requests();
        assert_eq!(seen.len(), 1, "status {status}");
        assert!(seen[0].starts_with("PUT "), "{}", seen[0]);
        let text = error.to_string();
        assert!(
            text.contains("instance metadata") && text.contains("IMDSv2"),
            "{text}"
        );
    }
}

#[tokio::test]
async fn an_empty_or_unsafe_role_name_is_refused() {
    for roles in ["", "\n", "../x\n", "a b\n", "a/b\n", "r?x=1\n"] {
        let server = serve(vec![
            Reply::json(200, "TOKEN"),
            Reply::json(200, roles),
            Reply::json(200, &success("AK", &expiry(3600))),
        ]);
        let error = imds(&server.url()).keys().await.err().unwrap();
        let seen = server.requests();
        assert_eq!(seen.len(), 2, "{roles:?}");
        assert!(error.to_string().contains("instance metadata"), "{error}");
    }
}

#[tokio::test]
async fn a_non_success_code_or_bad_json_is_an_error_without_the_body() {
    let bad = [
        format!("{{\"Code\":\"AssumeRoleUnauthorizedAccess\",\"Message\":\"{SECRET}\"}}"),
        format!("garbage {SECRET}"),
    ];
    for body in bad {
        let server = serve(script(&body));
        let error = imds(&server.url()).keys().await.err().unwrap();
        drop(server.requests());
        let text = format!("{error} {error:?}");
        assert!(text.contains("instance metadata"), "{text}");
        assert!(!text.contains(SECRET), "{text}");
    }
}

#[tokio::test]
async fn an_oversized_token_or_role_or_credentials_body_is_refused() {
    let big = "a".repeat(64 * 1024 + 1);
    let cases = [
        vec![Reply::json(200, &big)],
        vec![Reply::json(200, "T"), Reply::json(200, &big)],
        vec![
            Reply::json(200, "T"),
            Reply::json(200, "r\n"),
            Reply::json(200, &big),
        ],
    ];
    for replies in cases {
        let server = serve(replies);
        let error = imds(&server.url()).keys().await.err().unwrap();
        drop(server.requests());
        assert!(error.to_string().contains("larger than"), "{error}");
    }
}

#[tokio::test]
async fn a_silent_metadata_service_times_out_within_the_bound_without_retrying() {
    let (listener, url) = silent();
    let started = Instant::now();
    let error = imds(&url).keys().await.err().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    assert!(error.to_string().contains("timed out"), "{error}");
    listener.set_nonblocking(true).unwrap();
    let accepted = std::iter::from_fn(|| listener.accept().ok()).count();
    assert!(accepted <= 1, "one attempt only, saw {accepted}");
}

#[tokio::test]
async fn instance_credentials_are_cached_like_the_others() {
    let mut replies = script(&success("AK1", &expiry(3600)));
    replies.extend(script(&success("AK2", &expiry(3600))));
    let server = serve(replies);
    let source = imds(&server.url());
    assert_eq!(source.keys().await.unwrap().access_key, "AK1");
    assert_eq!(source.keys().await.unwrap().access_key, "AK1");
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn an_endpoint_that_is_not_http_is_refused_by_name() {
    for endpoint in ["ftp://127.0.0.1", "169.254.169.254", "file:///x"] {
        let error =
            RemoteCredentials::from_env(&env(&[("AWS_EC2_METADATA_SERVICE_ENDPOINT", endpoint)]))
                .err()
                .unwrap_or_else(|| panic!("{endpoint} must be refused"));
        assert!(
            error
                .to_string()
                .contains("AWS_EC2_METADATA_SERVICE_ENDPOINT"),
            "{error}"
        );
    }
}
