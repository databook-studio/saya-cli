//! How each configured server stands for one session, and the per-session
//! switch a host uses to hide a server's tools.
//!
//! Nothing here reaches a configuration file or another session: the switch is
//! a set held beside the started servers, read by the one predicate the
//! advertisement and the dispatch gate share. A status states a server's name,
//! how it stands and how many tools it offers — never its command, its
//! arguments or any value it was handed.

use super::McpTools;
use crate::mcp::client::roster::State;

/// The longest failure reason a status carries, in characters.
pub(crate) const MAX_ERROR_CHARS: usize = 200;

/// A server's reason as one redacted, bounded line without its name prefix.
pub(super) fn one_line(name: &str, reason: &str) -> String {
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
    if line.is_empty() {
        "the server could not be started".to_owned()
    } else {
        line
    }
}

/// How a server stands for this session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ServerState {
    /// Not ready yet: its tools join at the turn after it is.
    Starting,
    Connected,
    Failed,
    Disabled,
}

impl ServerState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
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
    /// Whether it failed by running out of time: it may only be slow to start.
    pub(crate) timed_out: bool,
}

impl McpTools {
    /// Every configured server in configuration order, as this session sees it.
    pub(crate) fn status(&self) -> Vec<ServerStatus> {
        let off = self.off().clone();
        (self.roster.rows().into_iter())
            .map(|row| {
                let mut status = ServerStatus {
                    state: ServerState::Disabled,
                    tools: 0,
                    error: None,
                    needs_sign_in: false,
                    timed_out: false,
                    name: row.name,
                };
                if off.contains(&status.name) {
                    return status;
                }
                status.needs_sign_in = row.needs_sign_in;
                match row.state {
                    State::Starting => status.state = ServerState::Starting,
                    State::Ready(server) => {
                        status.state = ServerState::Connected;
                        status.tools = server.tools().len();
                    }
                    State::Failed(why) => {
                        status.state = ServerState::Failed;
                        status.error = Some(one_line(&status.name, &why.words));
                        status.timed_out = why.timed_out;
                    }
                }
                status
            })
            .collect()
    }

    /// Switches `server` on or off for this session. `false` when no
    /// configured server has that name. Switching a failed server on does not
    /// reconnect it: it still reports why it failed.
    pub(crate) fn set_enabled(&self, server: &str, enabled: bool) -> bool {
        if !self.roster.knows(server) {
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
