//! A static OAuth client for a remote MCP server whose authorization server
//! does not register clients: the id is a plain setting, the secret a reference.

use saya_config::{
    ConfigFile, ConnectionsFile, McpTransport, ResolutionInput, ResolvedConfig, SecretRef, resolve,
};

fn input(toml: &str) -> ResolutionInput {
    ResolutionInput::new(ConnectionsFile::default())
        .with_user(ConfigFile::from_toml(toml).expect("fixture must parse"))
}

fn resolved(toml: &str) -> ResolvedConfig {
    resolve(input(toml)).expect("resolution succeeds")
}

fn refusal(toml: &str) -> String {
    match ConfigFile::from_toml(toml) {
        Err(error) => error.to_string(),
        Ok(file) => resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(file))
            .expect_err("must refuse")
            .to_string(),
    }
}

const BASE: &str = "[mcp_servers.r]\nurl = \"https://mcp.example.test/mcp\"\nauth = \"oauth\"\n";

#[test]
fn a_static_client_id_and_secret_reference_resolve() {
    let config = resolved(&format!(
        "{BASE}oauth_client_id = \"saya-app\"\noauth_client_secret = {{ env = \"R_SECRET\" }}\n"
    ));
    let McpTransport::Remote(remote) = config.mcp_servers.servers[0].transport() else {
        panic!("remote");
    };
    assert_eq!(remote.oauth_client_id(), Some("saya-app"));
    assert_eq!(
        remote.oauth_client_secret(),
        Some(&SecretRef::Env {
            env: "R_SECRET".into()
        })
    );
}

#[test]
fn the_client_id_alone_is_a_public_client_and_none_means_registration() {
    let config = resolved(&format!("{BASE}oauth_client_id = \"saya-app\"\n"));
    let McpTransport::Remote(remote) = config.mcp_servers.servers[0].transport() else {
        panic!("remote");
    };
    assert!(remote.oauth_client_secret().is_none());
    let config = resolved(BASE);
    let McpTransport::Remote(remote) = config.mcp_servers.servers[0].transport() else {
        panic!("remote");
    };
    assert!(remote.oauth_client_id().is_none());
}

#[test]
fn a_literal_secret_is_refused_and_never_echoed() {
    let message = refusal(&format!(
        "{BASE}oauth_client_id = \"a\"\noauth_client_secret = \"hunter2-literal\"\n"
    ));
    assert!(!message.contains("hunter2-literal"), "{message}");
}

#[test]
fn a_secret_without_an_id_is_refused() {
    let message = refusal(&format!("{BASE}oauth_client_secret = {{ env = \"X\" }}\n"));
    assert!(message.contains("oauth_client_id"), "{message}");
}

#[test]
fn a_client_without_oauth_is_refused() {
    let message = refusal(
        "[mcp_servers.r]\nurl = \"https://mcp.example.test/mcp\"\noauth_client_id = \"a\"\n",
    );
    assert!(message.contains("auth = \"oauth\""), "{message}");
}

#[test]
fn an_unusable_client_id_is_refused() {
    for bad in ["", "has space", "tab\\t", &"x".repeat(513)] {
        let message = refusal(&format!("{BASE}oauth_client_id = \"{bad}\"\n"));
        assert!(message.contains("oauth_client_id"), "{bad:?}: {message}");
    }
}

#[test]
fn a_stdio_entry_refuses_the_client_keys() {
    let message = refusal("[mcp_servers.p]\ncommand = \"prog\"\noauth_client_id = \"a\"\n");
    assert!(message.contains("oauth_client_id"), "{message}");
}
