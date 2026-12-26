//! How each configured server stands for one session, and the per-session
//! switch a host uses to hide a server's tools.
//!
//! Nothing here reaches a configuration file or another session: the switch is
//! a set held beside the started servers, read by the one predicate the
//! advertisement and the dispatch gate share. A status states a server's name,
//! how it stands and how many tools it offers — never its command, its
//! arguments or any value it was handed.

use super::McpServer;
use super::McpTools;
use crate::mcp::oauth::SignInFlag;

/// The longest failure reason a status carries, in characters.
pub(crate) const MAX_ERROR_CHARS: usize = 200;

/// How one configured server connected: the record kept per server.
pub(super) struct Outcome {
    name: String,
    tools: usize,
    error: Option<String>,
    sign_in: SignInFlag,
}

impl Outcome {
    pub(super) fn connected(server: &McpServer, sign_in: SignInFlag) -> Self {
        Self {
            name: server.name().to_owned(),
            tools: server.tools().len(),
            error: None,
            sign_in,
        }
    }

    /// A server that was tried and did not connect.
    pub(super) fn refused(name: &str, reason: &str, sign_in: SignInFlag) -> Self {
        Self {
            sign_in,
            ..Self::failed(name, reason)
        }
    }

    /// A server that did not connect, with the reason as the connection pass
    /// stated it: its own name prefix dropped, one redacted bounded line.
    pub(super) fn failed(name: &str, reason: &str) -> Self {
        let named = format!("mcp server {name:?}: ");
        let said = reason.strip_prefix(&named).unwrap_or(reason);
        let line = saya_types::redact(said);
        let line: String = line
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(MAX_ERROR_CHARS)
            .collect();
        Self {
            name: name.to_owned(),
            tools: 0,
            error: Some(if line.is_empty() {
                "the server could not be started".to_owned()
            } else {
                line
            }),
            sign_in: SignInFlag::default(),
        }
    }
}

/// How a server stands for this session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ServerState {
    Connected,
    Failed,
    Disabled,
}

impl ServerState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::Failed => "failed",
            Self::Disabled => "disabled",
        }
    }
}

/// One configured server as a host lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ServerStatus {
    pub(crate) name: String,
    pub(crate) state: ServerState,
    /// The tools the server offers this session: none while it is not
    /// connected or is switched off.
    pub(crate) tools: usize,
    pub(crate) error: Option<String>,
    /// Whether it waits for the person to sign in, also when that came up
    /// after it had connected.
    pub(crate) needs_sign_in: bool,
}

impl McpTools {
    /// Every configured server in configuration order, as this session sees it.
    pub(crate) fn status(&self) -> Vec<ServerStatus> {
        let off = self.off();
        self.outcomes
            .iter()
            .map(|outcome| {
                if off.contains(&outcome.name) {
                    return ServerStatus {
                        name: outcome.name.clone(),
                        state: ServerState::Disabled,
                        tools: 0,
                        error: None,
                        needs_sign_in: false,
                    };
                }
                ServerStatus {
                    name: outcome.name.clone(),
                    state: if outcome.error.is_some() {
                        ServerState::Failed
                    } else {
                        ServerState::Connected
                    },
                    tools: outcome.tools,
                    error: outcome.error.clone(),
                    needs_sign_in: outcome.sign_in.needed(),
                }
            })
            .collect()
    }

    /// Switches `server` on or off for this session. `false` when no
    /// configured server has that name. Switching a failed server on does not
    /// reconnect it: it still reports why it failed.
    pub(crate) fn set_enabled(&self, server: &str, enabled: bool) -> bool {
        if !self.outcomes.iter().any(|outcome| outcome.name == server) {
            return false;
        }
        let mut off = self.off();
        if enabled {
            off.remove(server);
        } else {
            off.insert(server.to_owned());
        }
        true
    }

    /// Whether `tool` (an exposed `mcp__<server>__<tool>` name) belongs to a
    /// server this session switched off. The one predicate the advertisement
    /// and the dispatch gate both read.
    pub(crate) fn is_switched_off(&self, tool: &str) -> bool {
        super::super::name::split(tool).is_some_and(|(server, _)| self.off().contains(server))
    }

    fn off(&self) -> std::sync::MutexGuard<'_, std::collections::BTreeSet<String>> {
        self.disabled
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
