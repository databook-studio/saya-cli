//! The loopback listener treats every connection as untrusted.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use super::fake_auth::get;
use crate::mcp::oauth::callback::Listener;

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
        .wait("s3cret", Duration::from_secs(20))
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
    let outcome = listener.wait("expected", Duration::from_secs(20)).await;
    assert!(outcome.expect_err("mismatch").contains("state mismatch"));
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
            .wait("expected", Duration::from_secs(20))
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
            .wait("ok", Duration::from_secs(20))
            .await
            .expect_err("no code")
            .contains("no authorization code")
    );
    second.await.expect("client");
}

#[tokio::test]
async fn the_listener_is_bound_to_loopback_only() {
    let listener = Listener::bind().await.expect("bind");
    assert!(listener.redirect_uri().starts_with("http://127.0.0.1:"));
}
