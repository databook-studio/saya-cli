//! Which addresses a server may name as places to sign in.

use crate::mcp::client::remote::tests::fake::{FakeServer, Reply};
use crate::mcp::oauth::addresses::may_name;
use crate::mcp::oauth::discovery::discover;
use crate::mcp::oauth::http;
use crate::mcp::oauth::register::register;
use crate::mcp::oauth::store::Registration;
use crate::mcp::oauth::token::{exchange_code, refresh};

use super::fake_auth::FakeAuth;
use super::flow::start;

/// A server under a name that is not this computer's, for tests of what such a
/// server may name.
fn elsewhere(auth: FakeAuth) -> (FakeServer, reqwest::Client, String) {
    let server = start(&auth);
    let port = url::Url::parse(&server.url("/")).unwrap().port().unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve("mcp.example.test", ([127, 0, 0, 1], port).into())
        .build()
        .expect("client");
    (
        server,
        client,
        format!("http://mcp.example.test:{port}/mcp"),
    )
}

#[tokio::test]
async fn a_server_elsewhere_may_not_name_this_computer() {
    let here = [
        "http://127.0.0.1:631/admin",
        "https://127.9.9.9/",
        "http://localhost:8080/run",
        "https://localhost./run",
        "https://api.localhost/",
        "http://[::1]:11434/api/pull",
        "https://[::ffff:127.0.0.1]/",
        "https://0.0.0.0/",
        "http://2130706433/",
    ];
    for address in here {
        let base = || {
            let mut auth = FakeAuth::new();
            auth.no_prm = true;
            auth.authorization_endpoint = Some("https://login.example.test/a".into());
            auth.token_endpoint = Some("https://login.example.test/t".into());
            auth.registration_endpoint = Some("https://login.example.test/r".into());
            auth
        };
        let (_server, client, url) = elsewhere(base());
        discover(&client, &url).await.expect("nothing is here");
        let fields = [
            "authorization_endpoint",
            "token_endpoint",
            "registration_endpoint",
        ];
        for field in fields {
            let mut auth = base();
            let named = Some(address.to_owned());
            match field {
                "authorization_endpoint" => auth.authorization_endpoint = named,
                "token_endpoint" => auth.token_endpoint = named,
                _ => auth.registration_endpoint = named,
            }
            let (_server, client, url) = elsewhere(auth);
            let error = discover(&client, &url).await.expect_err(address);
            let error = error.to_string();
            assert!(error.contains(&format!("unusable {field}")), "{error}");
        }
        // Nor as the server that signs people in: it is not asked at all.
        let mut auth = FakeAuth::new();
        auth.prm_resource = Some("http://mcp.example.test/".into());
        auth.authorization_server = Some(address.to_owned());
        let (server, client, url) = elsewhere(auth);
        let error = discover(&client, &url).await.expect_err(address);
        assert!(!error.to_string().is_empty());
        let asked = server.requests();
        assert!(
            asked
                .iter()
                .all(|r| !r.path.contains("authorization-server")),
            "{address}"
        );
    }
}

/// Company servers often have a public name and a sign-in host of their own
/// network; a server on this computer may name another one on it.
#[test]
fn addresses_of_the_local_network_and_of_a_server_here_are_taken() {
    let company = "https://mcp.corp.example/mcp";
    for named in [
        "https://10.1.2.3/t",
        "https://sso/t",
        "https://login.corp.local/t",
        "https://[fd00::1]/t",
    ] {
        assert!(may_name(company, named), "{named}");
        let plain = named.replace("https", "http");
        assert!(!may_name(company, &plain), "{plain}");
    }
    assert!(!may_name(company, "https://127.0.0.1/t"));
    assert!(!may_name("https://10.0.0.1/mcp", "http://localhost:1/t"));
    for here in [
        "http://localhost:1/mcp",
        "http://127.0.0.1:1/",
        "http://[::1]:1/",
    ] {
        assert!(may_name(here, "http://127.0.0.1:2/t"), "{here}");
        assert!(may_name(here, "https://login.example.test/t"), "{here}");
    }
}

/// An address that is taken may not send the request on to one that is not.
#[tokio::test]
async fn registration_and_token_requests_follow_no_redirect() {
    let elsewhere = FakeServer::start(|_| Reply::status(200));
    let target = elsewhere.url("/");
    let server = FakeServer::start(move |_| Reply::status(307).with("Location", &target));
    let client = http::client(true).expect("client");
    let to = server.url("/register");
    assert!(
        register(&client, &to, "http://127.0.0.1:1/callback")
            .await
            .is_err()
    );
    let registration = Registration {
        resource: server.url("/mcp"),
        client_id: "c".into(),
        token_endpoint: server.url("/token"),
        token_auth: Default::default(),
    };
    assert!(
        refresh(&client, &registration, None, "rt", "fake")
            .await
            .is_err()
    );
    let exchanged = exchange_code(&client, &registration, None, "code", "v", "r").await;
    assert!(exchanged.is_err());
    assert_eq!(server.requests().len(), 3);
    assert!(elsewhere.requests().is_empty());
}
