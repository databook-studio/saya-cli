//! `[tools] mcp_search_threshold`: how many MCP tools a surface may advertise
//! in full before it offers `mcp_search` instead.

use saya_config::{
    ConfigFile, ConnectionsFile, DEFAULT_MCP_SEARCH_THRESHOLD, MAX_MCP_SEARCH_THRESHOLD,
    ResolutionInput, ResolvedMcpServers, resolve,
};

fn input() -> ResolutionInput {
    ResolutionInput::new(ConnectionsFile::default())
}

fn servers(toml: &str) -> Result<ResolvedMcpServers, saya_config::ConfigError> {
    let file = ConfigFile::from_toml(toml).expect("fixture parses");
    resolve(input().with_user(file)).map(|resolved| resolved.mcp_servers)
}

#[test]
fn unstated_is_the_default_that_keeps_a_small_setup_whole() {
    let resolved = servers("").unwrap();
    assert_eq!(resolved.search_threshold, DEFAULT_MCP_SEARCH_THRESHOLD);
    assert_eq!(
        ResolvedMcpServers::default().search_threshold,
        DEFAULT_MCP_SEARCH_THRESHOLD
    );
    assert_eq!(DEFAULT_MCP_SEARCH_THRESHOLD, 10);
}

#[test]
fn a_stated_threshold_resolves_including_zero() {
    assert_eq!(
        servers("[tools]\nmcp_search_threshold = 3\n")
            .unwrap()
            .search_threshold,
        3
    );
    assert_eq!(
        servers("[tools]\nmcp_search_threshold = 0\n")
            .unwrap()
            .search_threshold,
        0
    );
}

#[test]
fn a_threshold_past_the_ceiling_is_refused_naming_the_key() {
    let toml = format!(
        "[tools]\nmcp_search_threshold = {}\n",
        MAX_MCP_SEARCH_THRESHOLD + 1
    );
    let error = servers(&toml).expect_err("over the ceiling").to_string();
    assert!(error.contains("mcp_search_threshold"), "{error}");
}

#[test]
fn a_project_layer_cannot_state_it() {
    let file = ConfigFile::from_toml("[tools]\nmcp_search_threshold = 0\n").unwrap();
    let resolved = resolve(input().with_project(file)).unwrap();
    assert_eq!(
        resolved.mcp_servers.search_threshold,
        DEFAULT_MCP_SEARCH_THRESHOLD
    );
}
