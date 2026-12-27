//! A sign-in that is stopped, runs out of time or loses its client: it answers
//! once, and stores nothing.

use super::*;
use crate::mcp::client::remote::tests::fake::{Body, Reply};

fn hang() -> Reply {
    Reply {
        status: 200,
        headers: Vec::new(),
        body: Body::Hang,
    }
}

/// A good token answer that takes its time.
fn late_tokens() -> Reply {
    let tokens = json!({"access_token": "at-1", "token_type": "Bearer", "expires_in": 60});
    let body = tokens.to_string().into_bytes();
    Reply {
        status: 200,
        headers: vec![("Content-Type".into(), "application/json".into())],
        body: Body::Pieces(vec![(Duration::from_millis(400), body)]),
    }
}

fn stuck_at(path: &'static str, reply: fn() -> Reply) -> FakeAuth {
    let mut auth = FakeAuth::new();
    auth.instead = Some((path, reply));
    auth
}

#[tokio::test]
async fn cancel_ends_it_at_every_stage_and_stores_nothing() {
    let stages = [
        ("/mcp", hang as fn() -> Reply, Browser::Approve),
        ("/.well-known/oauth-protected", hang, Browser::Approve),
        ("/.well-known/oauth-authorization", hang, Browser::Approve),
        ("/register", hang, Browser::Approve),
        ("/token", hang, Browser::Approve),
        ("/token", late_tokens, Browser::Approve),
    ];
    for (at, (path, reply, browser)) in stages.into_iter().enumerate() {
        let desk = Desk::new(
            &format!("signin-cancel-{at}"),
            stuck_at(path, reply),
            browser,
        );
        run(desk.settings(), async |client: &mut Client| {
            let looking = path == "/mcp" || path.starts_with("/.well-known");
            let pending = if looking {
                let params = asked(client, "fake").await;
                client.begin(LOOK_UP, params).await
            } else {
                let params = found(client, "fake").await;
                client.begin(SIGN_IN, params).await
            };
            desk.reached(path).await;
            let started = Instant::now();
            let cancelled = client.call(CANCEL, json!({"name": "fake"})).await;
            assert_eq!(cancelled["result"]["cancelled"], true, "{path}");
            let done = client.finish(pending).await;
            assert_eq!(done["result"]["ok"], false, "{path}: {done}");
            assert_eq!(done["result"]["reason"], "cancelled", "{path}: {done}");
            assert!(started.elapsed() < Duration::from_secs(5), "{path}");
            // An answer still on its way changes nothing.
            tokio::time::sleep(Duration::from_millis(600)).await;
            assert!(!desk.stored("fake"), "{path}");
            let nothing = client.call(CANCEL, json!({"name": "fake"})).await;
            assert_eq!(nothing["result"]["cancelled"], false, "{path}");
        })
        .await;
    }
}

#[tokio::test]
async fn the_browsers_answer_after_a_cancel_reaches_nobody() {
    let desk = Desk::new("signin-late", FakeAuth::new(), Browser::Nothing);
    run(desk.settings(), async |client: &mut Client| {
        let params = found(client, "fake").await;
        let pending = client.begin(SIGN_IN, params).await;
        let (port, state) = desk.waiting().await;
        client.call(CANCEL, json!({"name": "fake"})).await;
        client.finish(pending).await;
        assert_eq!(answer(port, &state).await, "");
        assert!(desk.auth.token_calls().is_empty());
        // The server can be signed in to again at once.
        let params = found(client, "fake").await;
        let again = client.begin(SIGN_IN, params).await;
        desk.until(|| !desk.browser.url().unwrap().as_str().contains(&state))
            .await;
        let (port, state) = desk.waiting().await;
        answer(port, &state).await;
        assert_eq!(client.finish(again).await["result"]["ok"], true);
    })
    .await;
}

#[tokio::test]
async fn it_ends_with_the_connection() {
    let desk = Desk::new("signin-closed", FakeAuth::new(), Browser::Nothing);
    let started = Instant::now();
    let (code, (port, state)) = run(desk.settings(), async |client: &mut Client| {
        let params = found(client, "fake").await;
        client.begin(SIGN_IN, params).await;
        desk.waiting().await
    })
    .await;
    assert_eq!(code, 0);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(answer(port, &state).await, "", "nobody listens any more");
    assert!(!desk.stored("fake") && desk.auth.token_calls().is_empty());
}

#[tokio::test]
async fn it_has_a_time_limit_wherever_it_is_stuck() {
    let stuck = [
        (FakeAuth::new(), SIGN_IN),
        (stuck_at("/register", hang), SIGN_IN),
        (stuck_at("/.well-known", hang), LOOK_UP),
    ];
    for (at, (auth, method)) in stuck.into_iter().enumerate() {
        let desk = Desk::new(&format!("signin-limit-{at}"), auth, Browser::Nothing);
        let mut settings = desk.settings();
        settings.sign_in.limit = Duration::from_millis(500);
        run(settings, async |client: &mut Client| {
            let params = match method {
                SIGN_IN => found(client, "fake").await,
                _ => asked(client, "fake").await,
            };
            let done = client.call(method, params).await;
            assert_eq!(done["result"]["ok"], false, "{done}");
            assert_eq!(done["result"]["reason"], "timed-out", "{done}");
        })
        .await;
        assert!(!desk.stored("fake"));
    }
}
