//! The container endpoint's URL policy and authorization token, against local
//! fake servers.

use super::{
    aws_container::container_url,
    aws_remote_tests::{SECRET, container, creds_json, env, expiry},
    loopback::{Reply, header, request_line, serve},
};

#[test]
fn the_relative_uri_targets_the_fixed_container_host() {
    let got = container_url(&env(&[(
        "AWS_CONTAINER_CREDENTIALS_RELATIVE_URI",
        "/v2/credentials/abc",
    )]));
    assert_eq!(
        got.unwrap().as_deref(),
        Some("http://169.254.170.2/v2/credentials/abc")
    );
    let bad = container_url(&env(&[("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI", "v2/x")]));
    assert!(bad.is_err());
    let host = container_url(&env(&[(
        "AWS_CONTAINER_CREDENTIALS_RELATIVE_URI",
        "@evil.example/x",
    )]));
    assert!(host.is_err());
}

#[test]
fn the_relative_uri_wins_over_the_full_uri() {
    let got = container_url(&env(&[
        ("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI", "/r"),
        (
            "AWS_CONTAINER_CREDENTIALS_FULL_URI",
            "https://example.com/f",
        ),
    ]));
    assert_eq!(got.unwrap().as_deref(), Some("http://169.254.170.2/r"));
}

#[test]
fn the_full_uri_is_https_or_a_loopback_or_container_host() {
    let allowed = [
        "https://creds.example.com/x",
        "http://127.0.0.1:8080/x",
        "http://127.9.9.9/x",
        "http://localhost:9/x",
        "http://[::1]:80/x",
        "http://169.254.170.2/x",
        "http://169.254.170.23/x",
        "http://[fd00:ec2::23]/x",
    ];
    let refused = [
        "http://example.com/x",
        "http://169.254.169.254/latest/meta-data",
        "http://10.0.0.5/x",
        "ftp://127.0.0.1/x",
        "file:///etc/passwd",
        "not a url",
        "",
    ];
    for url in allowed {
        let got = container_url(&env(&[("AWS_CONTAINER_CREDENTIALS_FULL_URI", url)]));
        assert_eq!(got.unwrap().as_deref(), Some(url), "{url}");
    }
    for url in refused {
        let got = container_url(&env(&[("AWS_CONTAINER_CREDENTIALS_FULL_URI", url)]));
        // An empty value is "not set", the rest are refused by name.
        match got {
            Err(error) => assert!(
                error
                    .to_string()
                    .contains("AWS_CONTAINER_CREDENTIALS_FULL_URI"),
                "{url}: {error}"
            ),
            Ok(None) => assert!(url.is_empty(), "{url}"),
            Ok(Some(_)) => panic!("{url} must be refused"),
        }
    }
}

#[tokio::test]
async fn the_container_endpoint_is_read_with_the_stated_authorization_token() {
    let server = serve(vec![Reply::json(200, &creds_json("AKCONT", &expiry(3600)))]);
    let source = container(
        &format!("{}/creds", server.url()),
        &[("AWS_CONTAINER_AUTHORIZATION_TOKEN", "tok-inline")],
    );
    assert_eq!(source.source_name(), "container endpoint");
    let keys = source.keys().await.unwrap();
    assert_eq!(keys.access_key, "AKCONT");
    assert_eq!(keys.secret_key.expose(), SECRET);
    assert_eq!(keys.session_token.unwrap().expose(), "TOK-AKCONT");
    let seen = server.requests();
    assert_eq!(request_line(&seen[0]), "GET /creds HTTP/1.1");
    assert_eq!(
        header(&seen[0], "authorization").as_deref(),
        Some("tok-inline")
    );
}

#[tokio::test]
async fn the_token_file_wins_over_the_inline_token_and_is_trimmed_and_reread() {
    let dir = std::env::temp_dir().join(format!("saya-aws-remote-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("token");
    std::fs::write(&file, "from-file\r\n").unwrap();
    let server = serve(vec![
        Reply::json(200, &creds_json("AK1", &expiry(60))),
        Reply::json(200, &creds_json("AK2", &expiry(60))),
    ]);
    let source = container(
        &format!("{}/c", server.url()),
        &[
            ("AWS_CONTAINER_AUTHORIZATION_TOKEN", "inline"),
            (
                "AWS_CONTAINER_AUTHORIZATION_TOKEN_FILE",
                file.to_str().unwrap(),
            ),
        ],
    );
    source.keys().await.unwrap();
    std::fs::write(&file, "rotated").unwrap();
    source.keys().await.unwrap();
    let seen = server.requests();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        header(&seen[0], "authorization").as_deref(),
        Some("from-file")
    );
    assert_eq!(
        header(&seen[1], "authorization").as_deref(),
        Some("rotated")
    );
}

#[tokio::test]
async fn no_token_means_no_authorization_header() {
    let server = serve(vec![Reply::json(200, &creds_json("AK", &expiry(3600)))]);
    container(&format!("{}/c", server.url()), &[])
        .keys()
        .await
        .unwrap();
    assert_eq!(header(&server.requests()[0], "authorization"), None);
}
