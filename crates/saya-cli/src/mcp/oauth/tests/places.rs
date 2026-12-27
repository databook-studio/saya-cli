//! What the person is told of the hosts a sign-in goes to.

use std::cell::Cell;
use std::sync::Arc;

use saya_config::MemoryKeyStore;

use super::fake_auth::{Browser, FakeAuth, ScriptedBrowser};
use super::flow::{oauth_servers, resolver_over, start, terminal};
use crate::mcp::oauth::addresses::Places;
use crate::mcp::oauth::login;

const SERVER: &str = "https://mcp.example.test/mcp";

fn places(page: &str, answer: &str) -> Places {
    Places::of(SERVER, page, answer).expect("hosts")
}

#[test]
fn one_host_is_said_in_one_line_and_others_by_name() {
    let own = places(
        "https://mcp.example.test/a",
        "https://MCP.example.test:443/t",
    );
    assert!(own.one_host());
    let own = own.words();
    assert_eq!(
        own,
        ["You sign in at: mcp.example.test, this server's own host"]
    );

    let page = "https://login.provider.example/a";
    let theirs = places(page, "https://mcp.example.test/t");
    assert!(!theirs.one_host());
    let words = theirs.words();
    assert_eq!(words[0], "You sign in at: login.provider.example");
    assert_eq!(
        words[1],
        "Your sign-in is then handed to: mcp.example.test, this server's own host"
    );
    // One sign-in host for both, or two of them, is no less told.
    assert!(!places(page, page).one_host());
    assert!(!places(SERVER, page).one_host());
}

#[test]
fn a_name_cannot_pass_for_another() {
    let long = format!(
        "https://login.provider.example.{}.elsewhere.test/a",
        ["a"; 80].join(".")
    );
    let cases = [
        // The end says whose a name is, so that is what a long one shows.
        (
            long.as_str(),
            "elsewhere.test (the end of a long name)",
            "login.provider",
        ),
        // Cyrillic letters, a direction mark, a port of its own.
        ("https://l\u{43e}gin.example/a", "xn--", "\u{43e}"),
        ("https://login.example:8443/a", "login.example:8443", "443,"),
        ("https://login%2Eexample/a", "login.example", "%"),
    ];
    for (address, shows, hides) in cases {
        let page = places(address, SERVER).page();
        assert!(page.contains(shows), "{page}");
        assert!(!page.contains(hides), "{page}");
        assert!(page.is_ascii() && page.len() < 160, "{page}");
    }
    assert!(
        places("https://l\u{43e}gin.example/a", SERVER)
            .page()
            .contains("look like others")
    );
    assert!(Places::of(SERVER, "https://a\u{202e}b.example/", SERVER).is_none());
}

#[test]
fn this_computer_is_one_host_by_any_of_its_names() {
    let here = Places::of(
        "http://localhost:1/",
        "http://127.0.0.1:2/",
        "http://[::1]:3/",
    );
    assert!(here.expect("hosts").one_host());
}

#[tokio::test]
async fn the_terminal_tells_other_hosts_before_the_browser_and_asks_only_then() {
    for (page, goes_on) in [
        (None, true),
        (Some("https://login.example.test/authorize"), true),
        (Some("https://login.example.test/authorize"), false),
    ] {
        let mut auth = FakeAuth::new();
        auth.authorization_endpoint = page.map(str::to_owned);
        let server = start(&auth);
        let keys = Arc::new(MemoryKeyStore::new());
        let browser = ScriptedBrowser::new(Browser::Approve, &auth);
        let asked = Cell::new(0);
        let answers = || {
            assert!(browser.url().is_none(), "the browser came first");
            asked.set(asked.get() + 1);
            goes_on
        };
        let resolver = resolver_over(&keys);
        let mut terminal = terminal(&resolver, &browser);
        terminal.goes_on = &answers;
        let mut out = Vec::new();
        let outcome = login(&oauth_servers(&server), "fake", &terminal, &mut out).await;
        let said = String::from_utf8(out).expect("text");
        assert_eq!(outcome.is_ok(), goes_on, "{outcome:?}");
        assert_eq!(asked.get(), usize::from(page.is_some()));
        assert_eq!(browser.url().is_some(), goes_on);
        if page.is_some() {
            assert!(
                said.starts_with("You sign in at: login.example.test\n"),
                "{said}"
            );
        } else {
            assert!(
                said.starts_with("Sign in to fake in your browser:\n"),
                "{said}"
            );
        }
    }
}
