//! Discovery treats both metadata documents as hostile input.

use crate::mcp::client::remote::tests::fake::{FakeServer, Reply};
use crate::mcp::oauth::discovery::{discover, metadata_param};
use crate::mcp::oauth::http;

use super::fake_auth::FakeAuth;
use super::flow::start;

async fn discovered(auth: &FakeAuth) -> (Result<String, String>, FakeServer) {
    let server = start(auth);
    let client = http::client(true).expect("client");
    let outcome = discover(&client, &server.url("/mcp"))
        .await
        .map(|found| found.token_endpoint)
        .map_err(|error| error.to_string());
    (outcome, server)
}

#[tokio::test]
async fn a_well_formed_server_is_discovered() {
    let (outcome, server) = discovered(&FakeAuth::new()).await;
    assert_eq!(outcome, Ok(server.url("/token")));
}

#[tokio::test]
async fn a_server_with_no_resource_metadata_is_its_own_authorization_server() {
    let mut auth = FakeAuth::new();
    auth.no_prm = true;
    let (outcome, server) = discovered(&auth).await;
    assert_eq!(outcome, Ok(server.url("/token")));
}

#[tokio::test]
async fn resource_metadata_naming_another_server_is_refused() {
    let mut auth = FakeAuth::new();
    auth.prm_resource = Some("https://other.example.test/mcp".into());
    let (outcome, _) = discovered(&auth).await;
    assert!(outcome.expect_err("mix-up").contains("different server"));
}

#[tokio::test]
async fn metadata_naming_another_issuer_is_refused() {
    let mut auth = FakeAuth::new();
    auth.issuer = Some("https://other.example.test".into());
    let (outcome, _) = discovered(&auth).await;
    assert!(outcome.expect_err("issuer").contains("different issuer"));
}

#[tokio::test]
async fn an_endpoint_that_is_plain_http_off_loopback_is_refused() {
    let mut auth = FakeAuth::new();
    auth.token_endpoint = Some("http://evil.example.test/token".into());
    let (outcome, _) = discovered(&auth).await;
    assert!(
        outcome
            .expect_err("endpoint")
            .contains("unusable token_endpoint")
    );
    let mut auth = FakeAuth::new();
    auth.authorization_endpoint = Some("javascript:alert(1)".into());
    let (outcome, _) = discovered(&auth).await;
    assert!(
        outcome
            .expect_err("endpoint")
            .contains("unusable authorization_endpoint")
    );
}

#[tokio::test]
async fn a_server_without_s256_is_refused() {
    let mut auth = FakeAuth::new();
    auth.s256 = false;
    let (outcome, _) = discovered(&auth).await;
    assert!(outcome.expect_err("pkce").contains("S256"));
}

#[tokio::test]
async fn a_metadata_redirect_to_another_origin_is_not_followed() {
    let elsewhere = FakeServer::start(|_| Reply::status(200));
    let target = elsewhere.url("/.well-known/oauth-authorization-server");
    let server = FakeServer::start(move |request| {
        if request.path.starts_with("/.well-known/") {
            Reply::status(302).with("Location", &target)
        } else {
            Reply::status(404)
        }
    });
    let client = http::client(true).expect("client");
    let outcome = discover(&client, &server.url("/mcp")).await;
    assert!(outcome.is_err());
    assert!(
        elsewhere.requests().is_empty(),
        "{:?}",
        elsewhere.requests()
    );
}

#[tokio::test]
async fn a_challenge_pointing_metadata_at_another_origin_is_ignored() {
    let elsewhere = FakeServer::start(|_| Reply::status(200));
    let target = format!("Bearer resource_metadata=\"{}\"", elsewhere.url("/prm"));
    let auth = FakeAuth::new();
    let server = FakeServer::start(move |request| {
        if request.method == "POST" && request.path == "/mcp" {
            Reply::status(401).with("WWW-Authenticate", &target)
        } else {
            auth.reply(request)
        }
    });
    let client = http::client(true).expect("client");
    let found = discover(&client, &server.url("/mcp"))
        .await
        .expect("falls back to well-known");
    assert_eq!(found.token_endpoint, server.url("/token"));
    assert!(
        elsewhere.requests().is_empty(),
        "{:?}",
        elsewhere.requests()
    );
}

#[tokio::test]
async fn an_oversized_metadata_document_is_refused() {
    let server = FakeServer::start(|request| {
        if request.path.starts_with("/.well-known/") {
            Reply {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: crate::mcp::client::remote::tests::fake::Body::Bytes(vec![b' '; 200_000]),
            }
        } else {
            Reply::status(404)
        }
    });
    let client = http::client(true).expect("client");
    let outcome = discover(&client, &server.url("/mcp")).await;
    assert!(
        outcome
            .expect_err("too large")
            .to_string()
            .contains("larger than")
    );
}

#[test]
fn the_challenge_parameter_is_read_quoted_or_bare_and_never_panics() {
    assert_eq!(
        metadata_param("Bearer realm=\"x\", resource_metadata=\"https://a/b\"").as_deref(),
        Some("https://a/b")
    );
    assert_eq!(
        metadata_param("Bearer resource_metadata=https://a/b, x=y").as_deref(),
        Some("https://a/b")
    );
    for hostile in [
        "",
        "resource_metadata=",
        "resource_metadata=\"",
        "resource_metadata=\"\"",
        "\u{0}\u{ffff}resource_metadata=é",
    ] {
        let _ = metadata_param(hostile);
    }
}
