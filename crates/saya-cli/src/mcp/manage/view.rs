//! The configured servers as shown before anything starts: what configuration
//! alone says. Nothing here starts or contacts a server.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use saya_config::{
    ConfigFile, ConnectionsFile, KeyStore, MapSecretResolver, McpTransport, ResolutionInput,
    ResolvedMcpServer,
};
use serde_json::Value;

use crate::config::layer_name::layer;
use crate::config::runtime::RuntimeConfig;
use crate::mcp::oauth;
use crate::mcp::statement::{Parts, digest, statement};

/// The most rows one listing carries.
const MAX_ROWS: usize = 32;

/// One server: its statement, the layer that states it, and where it stands.
pub(crate) struct Listed {
    pub(crate) statement: Value,
    pub(crate) layer: &'static str,
    pub(crate) editable: bool,
    pub(crate) used: bool,
    /// For a project's entry that is not in use: whether one in use has its name.
    pub(crate) same_name_as_used: Option<bool>,
    /// For a server in use: `signed-in`, `needed`, `unknown` (no key store) or
    /// `not-used`.
    pub(crate) sign_in: Option<&'static str>,
}

pub(crate) struct Listing {
    pub(crate) servers: Vec<Listed>,
    pub(crate) truncated: bool,
    pub(crate) project_problem: Option<&'static str>,
}

/// Where a server a session starts is started from.
fn folder() -> PathBuf {
    std::env::current_dir().unwrap_or_default()
}

/// The layer that states server `name`.
pub(crate) fn layer_of(runtime: &RuntimeConfig, name: &str) -> &'static str {
    decided_by(runtime, name).0
}

/// The layer that states server `name`, and whether it may be changed from
/// here: only what the user's file (or nothing) states.
pub(super) fn decided_by(runtime: &RuntimeConfig, name: &str) -> (&'static str, bool) {
    let origin = runtime
        .resolved
        .provenance
        .get(&format!("mcp_servers.{name}"));
    let layer = origin.map_or("default", |origin| layer(&origin.source));
    (layer, matches!(layer, "default" | "user"))
}

pub(crate) fn resolver(runtime: &RuntimeConfig, keys: &Arc<dyn KeyStore>) -> MapSecretResolver {
    MapSecretResolver::new(runtime.secret_values.clone()).with_key_store(Arc::clone(keys))
}

fn described(server: &ResolvedMcpServer, resolver: &MapSecretResolver) -> Value {
    statement(
        server.name(),
        &Parts::of_resolved(server),
        &folder(),
        Some(resolver),
    )
}

fn sign_in_state(server: &ResolvedMcpServer, keys: &Arc<dyn KeyStore>) -> &'static str {
    match server.transport() {
        McpTransport::Remote(remote) if remote.oauth() => {
            oauth::sign_in_status(server.name(), remote.url(), Arc::clone(keys)).state()
        }
        _ => "not-used",
    }
}

/// The servers in use, then those the file of the project at `project` names
/// that are not.
pub(crate) fn list(
    runtime: &RuntimeConfig,
    keys: &Arc<dyn KeyStore>,
    project: Option<&Path>,
) -> Listing {
    let resolver = resolver(runtime, keys);
    let mut servers: Vec<Listed> = runtime
        .resolved
        .mcp_servers
        .servers
        .iter()
        .map(|server| {
            let (layer, editable) = decided_by(runtime, server.name());
            Listed {
                statement: described(server, &resolver),
                layer,
                editable,
                used: true,
                same_name_as_used: None,
                sign_in: Some(sign_in_state(server, keys)),
            }
        })
        .collect();
    let mut project_problem = None;
    if let Some(project) = project {
        let path = crate::config::sources::Paths::discover(project, &folder()).project_config;
        match crate::config::sources::read_config(&path) {
            Ok(file) => {
                let stated = file
                    .map(|file| file.mcp_servers.servers)
                    .unwrap_or_default();
                // Bounded before any work: the file is not the person's.
                for (name, entry) in stated.into_iter().take(MAX_ROWS + 1) {
                    let in_use = runtime
                        .resolved
                        .mcp_servers
                        .servers
                        .iter()
                        .any(|server| server.name() == name);
                    // A trusted project's entry is the row already listed.
                    if in_use && decided_by(runtime, &name).0 == "project" {
                        continue;
                    }
                    servers.push(Listed {
                        statement: statement(&name, &Parts::of_file(&entry), project, None),
                        layer: "project",
                        editable: false,
                        used: false,
                        same_name_as_used: Some(in_use),
                        sign_in: None,
                    });
                }
            }
            // The error could quote the file, which may be a link to anything.
            Err(_) => project_problem = Some("this folder's .saya/config.toml could not be read"),
        }
    }
    let truncated = servers.len() > MAX_ROWS;
    servers.truncate(MAX_ROWS);
    Listing {
        servers,
        truncated,
        project_problem,
    }
}

/// The servers a planned file would configure.
pub(super) fn planned(content: &str) -> Result<Vec<ResolvedMcpServer>, String> {
    let file = ConfigFile::from_toml(content).map_err(|error| error.to_string())?;
    saya_config::resolve(ResolutionInput::new(ConnectionsFile::default()).with_user(file))
        .map(|resolved| resolved.mcp_servers.servers)
        .map_err(|error| error.to_string())
}

/// The statement of each server a planned file sets, for the person to see in
/// full.
pub(crate) fn statements(
    runtime: &RuntimeConfig,
    keys: &Arc<dyn KeyStore>,
    content: &str,
    names: &[String],
) -> Vec<Value> {
    let resolver = resolver(runtime, keys);
    planned(content)
        .unwrap_or_default()
        .iter()
        .filter(|server| names.iter().any(|name| name == server.name()))
        .map(|server| described(server, &resolver))
        .collect()
}

/// Why no server is there to test.
pub(crate) enum Unknown {
    /// The planned file does not read.
    Planned(String),
    NoSuchServer,
    /// A saved server that is not the one the person was shown.
    Changed,
}

/// The server a test names: from a planned file, or saved and unchanged since
/// its statement, with digest `shown`, was read.
pub(crate) fn chosen_for_test(
    runtime: &RuntimeConfig,
    content: Option<&str>,
    name: &str,
    shown: Option<&str>,
) -> Result<ResolvedMcpServer, Unknown> {
    let servers = match content {
        Some(content) => planned(content).map_err(Unknown::Planned)?,
        None => runtime.resolved.mcp_servers.servers.clone(),
    };
    let server = servers
        .into_iter()
        .find(|server| server.name() == name)
        .ok_or(Unknown::NoSuchServer)?;
    if content.is_none() {
        let now = digest(name, &Parts::of_resolved(&server), &folder());
        if shown != Some(now.as_str()) {
            return Err(Unknown::Changed);
        }
    }
    Ok(server)
}
