//! The loopback listener treats every connection as untrusted.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use super::fake_auth::get;
use crate::mcp::oauth::callback::{Expected, Listener};
use crate::mcp::oauth::command::Failure;
use crate::mcp::oauth::{AuthError, Ended};

fn expected(state: &str) -> Expected<'_> {
    Expected {
        state,
        issuer: "https://login.example.test",
        names_itself: false,
    }
}

fn port_of(listener: &Listener) -> u16 {
    listener
        .redirect_uri()
        .rsplit(':')
        .next()
        .and_then(|rest| rest.split('/').next())
        .and_then(|port| port.parse().ok())
        .expect("port")
}

#[tokio::test]
async fn junk_requests_are_ignored_and_the_real_redirect_still_lands() {
    let listener = Listener::bind().await.expect("bind");
    let port = port_of(&listener);
    let noise = tokio::task::spawn_blocking(move || {
        // Wrong Host (a DNS-rebinding page), wrong path, wrong method, an
        // oversized head, and a connection that sends nothing.
        let rebinding = get(port, "/callback?code=x&state=s3cret", "evil.example.test");
        let wrong_path = get(port, "/other", &format!("127.0.0.1:{port}"));
        let mut post = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let _ = write!(
            post,
            "POST /callback HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
        );
        let mut sink = String::new();
        let _ = post.read_to_string(&mut sink);
        let mut big = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let _ = big.write_all(&vec![b'a'; 20_000]);
        let mut sink = String::new();
        let _ = big.read_to_string(&mut sink);
        let idle = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        drop(idle);
        let real = get(
            port,
            "/callback?code=good&state=s3cret",
            &format!("127.0.0.1:{port}"),
        );
        (rebinding, wrong_path, real)
    });
    let code = listener
        .wait(&expected("s3cret"), Duration::from_secs(20))
        .await
        .expect("the real redirect is accepted");
    assert_eq!(code, "good");
    let (rebinding, wrong_path, real) = noise.await.expect("noise");
    assert!(rebinding.starts_with("HTTP/1.1 400"), "{rebinding}");
    assert!(wrong_path.starts_with("HTTP/1.1 404"), "{wrong_path}");
    assert!(real.contains("200 OK"), "{real}");
    assert!(
        !rebinding.contains("s3cret") && !real.contains("good"),
        "nothing sent is echoed back"
    );
}

#[tokio::test]
async fn a_wrong_state_ends_the_wait_at_once() {
    let listener = Listener::bind().await.expect("bind");
    let port = port_of(&listener);
    let client = tokio::task::spawn_blocking(move || {
        get(
            port,
            "/callback?code=x&state=nope",
            &format!("127.0.0.1:{port}"),
        )
    });
    let outcome = listener
        .wait(&expected("expected"), Duration::from_secs(20))
        .await;
    let why = outcome.expect_err("mismatch").to_string();
    assert!(why.contains("state mismatch"));
    assert!(client.await.expect("client").starts_with("HTTP/1.1 400"));
}

#[tokio::test]
async fn a_missing_state_is_a_mismatch_and_a_missing_code_is_refused() {
    let listener = Listener::bind().await.expect("bind");
    let port = port_of(&listener);
    let first = tokio::task::spawn_blocking(move || {
        get(port, "/callback?code=x", &format!("127.0.0.1:{port}"))
    });
    assert!(
        listener
            .wait(&expected("expected"), Duration::from_secs(20))
            .await
            .is_err()
    );
    first.await.expect("client");
    let listener = Listener::bind().await.expect("bind");
    let port = port_of(&listener);
    let second = tokio::task::spawn_blocking(move || {
        get(port, "/callback?state=ok", &format!("127.0.0.1:{port}"))
    });
    assert!(
        listener
            .wait(&expected("ok"), Duration::from_secs(20))
            .await
            .expect_err("no code")
            .to_string()
            .contains("no authorization code")
    );
    second.await.expect("client");
}

#[tokio::test]
async fn the_listener_is_bound_to_loopback_only() {
    let listener = Listener::bind().await.expect("bind");
    assert!(listener.redirect_uri().starts_with("http://127.0.0.1:"));
}

/// Every answer that names its server names the one that was asked, and one
/// that always names itself is not answered for by silence.
#[tokio::test]
async fn an_answer_is_taken_only_from_the_issuer_that_was_asked() {
    const OURS: &str = "&iss=https%3A%2F%2Flogin.example.test";
    const OTHERS: &str = "&iss=https%3A%2F%2Flogin.provider.example";
    let both = format!("{OURS}{OTHERS}");
    let cases = [
        ("", false, true),
        ("", true, false),
        (OURS, true, true),
        ("&iss=https%3A%2F%2Flogin.example.test%2F", false, true),
        (
            "&iss=https%3A%2F%2Flogin.example.test%2Ftenant",
            false,
            false,
        ),
        ("&iss=", false, false),
        (OTHERS, false, false),
        (both.as_str(), false, false),
    ];
    for (named, names_itself, taken) in cases {
        for answer in ["code=good", "error=access_denied"] {
            let listener = Listener::bind().await.expect("bind");
            let port = port_of(&listener);
            let target = format!("/callback?{answer}&state=s{named}");
            let browser = tokio::task::spawn_blocking(move || {
                get(port, &target, &format!("127.0.0.1:{port}"))
            });
            let expected = Expected {
                names_itself,
                ..expected("s")
            };
            let outcome = listener.wait(&expected, Duration::from_secs(20)).await;
            browser.await.expect("browser");
            let refused = outcome.as_ref().err();
            let mixed_up = refused.is_some_and(|why| why.to_string().contains("issuer mismatch"));
            assert_eq!(mixed_up, !taken, "{answer}{named}: {outcome:?}");
            assert_eq!(outcome.is_ok(), taken && answer == "code=good");
        }
    }
}

/// The wait here and the limit on the whole sign-in run out together. Either
/// one first, the person is told that time ran out.
#[tokio::test]
async fn a_browser_that_never_comes_back_is_out_of_time_and_no_failure() {
    let listener = Listener::bind().await.expect("bind");
    let ended = listener.wait(&expected("s"), Duration::ZERO).await;
    let why = ended.expect_err("nobody came");
    assert!(matches!(why, AuthError::TimedOut), "{why}");
    assert_eq!(Ended::of(Err(Failure::of("mail", &why))), Ended::TimedOut);
    let refused = Failure::of("mail", &AuthError::Protocol("no".to_owned()));
    assert!(matches!(Ended::of(Err(refused)), Ended::Failed(_)));
}
