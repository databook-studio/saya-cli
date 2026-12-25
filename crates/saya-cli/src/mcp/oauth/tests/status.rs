//! `saya mcp list`: who is signed in, read from the key store, with no token
//! anywhere in what is printed.

use std::sync::Arc;

use saya_config::{ConfigFile, ConnectionsFile, KeyStore, MemoryKeyStore, ResolutionInput};
use serde_json::{Value, json};

use crate::cli::FormatArg;
use crate::mcp::list::render;

const URL: &str = "https://mcp.example.test/mcp";
const ACCESS: &str = "at-LEAK-0123";
const REFRESH: &str = "rt-LEAK-4567";

/// Whether a refresh token is kept, when the access token ends, and the URL the
/// sign-in was issued for.
type Seeded<'a> = Option<(bool, Option<u64>, &'a str)>;

fn table() -> saya_config::ResolvedMcpServers {
    let toml = format!(
        "[mcp_servers.team]\nurl = \"{URL}\"\nauth = \"oauth\"\n\
         [mcp_servers.open]\nurl = \"https://open.example.test/mcp\"\n\
         [mcp_servers.local]\ncommand = \"prog\"\n"
    );
    saya_config::resolve(
        ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml(&toml).expect("parses")),
    )
    .expect("resolves")
    .mcp_servers
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs()
}

fn seed(keys: &MemoryKeyStore, resource: &str, refresh: bool, expires_at: Option<u64>) {
    keys.set("mcp-oauth:team:access", ACCESS).expect("set");
    if refresh {
        keys.set("mcp-oauth:team:refresh", REFRESH).expect("set");
    }
    keys.set(
        "mcp-oauth:team:meta",
        &json!({
            "resource": resource,
            "client_id": "client-LEAK-id",
            "token_endpoint": "https://auth.example.test/token",
            "expires_at": expires_at,
        })
        .to_string(),
    )
    .expect("set");
}

fn text(keys: &Arc<MemoryKeyStore>) -> String {
    render(
        &table(),
        Arc::clone(keys) as Arc<dyn KeyStore>,
        FormatArg::Text,
        &|_| "user",
    )
}

fn team_line(output: &str) -> &str {
    output
        .lines()
        .find(|l| l.starts_with("team"))
        .expect("team listed")
}

#[test]
fn every_state_reads_plainly_and_no_token_is_printed() {
    let cases: [(Seeded<'_>, &str); 6] = [
        (None, "signed out"),
        (Some((true, Some(now() + 3600), URL)), "signed in"),
        (Some((true, None, URL)), "signed in"),
        (Some((true, Some(1), URL)), "expired, refreshable"),
        (Some((false, Some(1), URL)), "expired, sign in again"),
        (
            Some((true, Some(now() + 3600), "https://other.example.test/mcp")),
            "signed out",
        ),
    ];
    for (seeded, expected) in cases {
        let keys = Arc::new(MemoryKeyStore::new());
        if let Some((refresh, expires, resource)) = seeded {
            seed(&keys, resource, refresh, expires);
        }
        let output = text(&keys);
        assert!(
            team_line(&output).contains(expected),
            "{expected}: {output}"
        );
        for secret in [ACCESS, REFRESH, "client-LEAK-id", "auth.example.test"] {
            assert!(!output.contains(secret), "{secret} leaked: {output}");
        }
    }
}

#[test]
fn other_servers_are_listed_with_their_kind_and_no_sign_in_state() {
    let output = text(&Arc::new(MemoryKeyStore::new()));
    assert!(
        output
            .lines()
            .any(|l| l.starts_with("open") && l.contains("no sign-in"))
    );
    assert!(
        output
            .lines()
            .any(|l| l.starts_with("local") && l.contains("stdio"))
    );
    // The origin only: a path or a query may carry a credential.
    assert!(!output.contains("test/mcp"), "no path is printed: {output}");
}

#[test]
fn an_unavailable_key_store_is_said_not_guessed() {
    let keys: Arc<dyn KeyStore> = Arc::new(MemoryKeyStore::unavailable());
    let output = render(&table(), keys, FormatArg::Text, &|_| "user");
    assert!(
        team_line(&output).contains("unknown: no key store"),
        "{output}"
    );
}

#[test]
fn json_and_ndjson_carry_the_same_facts() {
    let keys = Arc::new(MemoryKeyStore::new());
    seed(&keys, URL, true, Some(1));
    let json_out = render(
        &table(),
        Arc::clone(&keys) as Arc<dyn KeyStore>,
        FormatArg::Json,
        &|_| "user",
    );
    let value: Value = serde_json::from_str(&json_out).expect("one JSON document");
    let team = value["servers"]
        .as_array()
        .and_then(|all| all.iter().find(|s| s["name"] == "team"))
        .expect("team");
    assert_eq!(team["sign_in"], "expired_refreshable");
    let lines = render(
        &table(),
        Arc::clone(&keys) as Arc<dyn KeyStore>,
        FormatArg::Ndjson,
        &|_| "user",
    );
    assert_eq!(lines.lines().count(), 3);
    for secret in [ACCESS, REFRESH, "client-LEAK-id"] {
        assert!(!json_out.contains(secret) && !lines.contains(secret));
    }
}
