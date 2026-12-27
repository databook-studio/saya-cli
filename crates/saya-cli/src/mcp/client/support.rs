//! The fixture harness the client's tests share: a configured server built the
//! way a user's configuration builds one, and the two fakes a consent test
//! needs.
//!
//! The servers come from a real `[mcp_servers]` table through the real resolve
//! path, not from a struct literal: the bounds this module's tests care about
//! are the ones resolution applies, and a hand-built value would skip them.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use saya_agent::{ApprovalPolicy, CancellationToken};
use saya_config::{
    ConfigFile, ConnectionsFile, MapSecretResolver, ResolutionInput, ResolvedMcpServers,
};
use serde_json::Value;

use super::McpTools;
use super::fixture;
use crate::agent::tools::consent::{Caller, Operator};

/// The timeouts a fixture server is configured with. Generous on purpose: the
/// bound these tests are about is the client's own, and a loaded test host
/// starting a shell must not read as a server that failed to answer.
pub(crate) const TIMEOUTS: (u64, u64) = (20_000, 20_000);

/// The compiled fixture server the client's tests start.
pub(crate) struct Fixture {
    binary: PathBuf,
}

impl Fixture {
    pub(crate) fn new(label: &str) -> Self {
        Self {
            binary: fixture::server_binary(label),
        }
    }

    /// The resolved `[mcp_servers]` table for this fixture: one server named
    /// `fixture`, running the example binary, handed exactly `vars` from the
    /// resolver.
    pub(crate) fn servers(
        &self,
        vars: &[(&str, &str)],
        timeouts: (u64, u64),
    ) -> ResolvedMcpServers {
        self.servers_searching(vars, timeouts, None)
    }

    /// The same table with `[tools] mcp_search_threshold` stated.
    pub(crate) fn servers_searching(
        &self,
        vars: &[(&str, &str)],
        timeouts: (u64, u64),
        threshold: Option<usize>,
    ) -> ResolvedMcpServers {
        let env = vars
            .iter()
            .map(|(name, _)| format!("{name} = {{ env = \"{name}\" }}"))
            .collect::<Vec<_>>()
            .join(", ");
        let toml = format!(
            "{}[mcp_servers.fixture]\ncommand = '{}'\nstartup_timeout_ms = {}\n\
             call_timeout_ms = {}\nenv = {{ {env} }}\n",
            threshold.map_or_else(String::new, |count| format!(
                "[tools]\nmcp_search_threshold = {count}\n"
            )),
            self.binary.display(),
            timeouts.0,
            timeouts.1,
        );
        let resolved = saya_config::resolve(
            ResolutionInput::new(ConnectionsFile::default())
                .with_user(ConfigFile::from_toml(&toml).expect("the fixture table parses")),
        )
        .expect("the fixture table resolves");
        resolved.mcp_servers
    }

    /// Servers that each answer after so many milliseconds. One that is
    /// `quick` states its own time, so the first message waits for it; the
    /// others are waited for `first_wait`.
    pub(crate) fn slow_servers(
        &self,
        servers: &[(&str, u64)],
        first_wait: Duration,
        threshold: Option<usize>,
    ) -> (ResolvedMcpServers, MapSecretResolver) {
        let mut toml = threshold.map_or_else(String::new, |count| {
            format!("[tools]\nmcp_search_threshold = {count}\n")
        });
        let mut vars = Vec::new();
        for (name, delay) in servers {
            let variable = format!("DELAY_{}", name.to_uppercase());
            let stated = if *name == "quick" {
                "startup_timeout_ms = 20000\n"
            } else {
                ""
            };
            toml.push_str(&format!(
                "[mcp_servers.{name}]\ncommand = '{}'\n{stated}\
                 env = {{ FIXTURE_DELAY_MS = {{ env = \"{variable}\" }} }}\n",
                self.binary.display()
            ));
            vars.push((variable, delay.to_string()));
        }
        let input = ResolutionInput::new(ConnectionsFile::default())
            .with_user(ConfigFile::from_toml(&toml).expect("the fixture table parses"));
        let mut servers = saya_config::resolve(input)
            .expect("the fixture table resolves")
            .mcp_servers;
        servers.first_wait = first_wait;
        (servers, MapSecretResolver::new(vars))
    }

    pub(crate) fn resolver(&self, vars: &[(&str, &str)]) -> MapSecretResolver {
        MapSecretResolver::new(
            vars.iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
        )
    }
}

/// One composed client, under `policy`, against the session's own caller.
pub(crate) fn lane(
    servers: &ResolvedMcpServers,
    resolver: &MapSecretResolver,
    policy: ApprovalPolicy,
    operator: Option<Arc<dyn Operator>>,
) -> Option<Arc<McpTools>> {
    lane_with_cancellation(
        servers,
        resolver,
        policy,
        operator,
        CancellationToken::new(),
    )
}

/// The same client, with the cancellation token a test controls.
pub(crate) fn lane_with_cancellation(
    servers: &ResolvedMcpServers,
    resolver: &MapSecretResolver,
    policy: ApprovalPolicy,
    operator: Option<Arc<dyn Operator>>,
    cancellation: CancellationToken,
) -> Option<Arc<McpTools>> {
    McpTools::connect(
        servers,
        Arc::new(resolver.clone()),
        policy,
        operator,
        &Caller::Session,
        cancellation,
    )
}

/// An operator that answers `approve` and remembers every line it was shown.
pub(crate) struct RecordingOperator {
    approve: bool,
    subjects: Mutex<Vec<String>>,
}

pub(crate) fn recording_operator(approve: bool) -> Arc<RecordingOperator> {
    Arc::new(RecordingOperator {
        approve,
        subjects: Mutex::new(Vec::new()),
    })
}

impl RecordingOperator {
    /// The line of every ask this operator answered, in order.
    pub(crate) fn subjects(&self) -> Vec<String> {
        self.subjects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

#[async_trait]
impl Operator for RecordingOperator {
    async fn ask(&self, subject: &str, _arguments: &Value) -> bool {
        self.subjects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(subject.to_owned());
        self.approve
    }
}
