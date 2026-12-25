//! One server started or contacted once, to say what it offers, and stopped
//! with everything it started. Nothing of it reaches a session.

use std::sync::Arc;
use std::time::Duration;

use saya_config::{ResolvedMcpServer, SecretResolver};

use super::stop::Stop;
use crate::agent::tools::shell_policy::sanitise_prompt_text;

/// The longest a test runs, whatever the entry's own timeouts say.
pub(crate) const TEST_SECONDS: u64 = 30;
/// How much of one description an answer carries.
const DESCRIPTION_CHARS: usize = 400;
const MAX_DROPPED: usize = 8;

/// What a server offered.
pub(crate) struct Offered {
    /// Name and description of each tool, as data to show.
    pub(crate) tools: Vec<(String, String)>,
    /// Why tools it advertised are not among them.
    pub(crate) dropped: Vec<String>,
}

/// The text with the values the server was handed scrubbed, on one line.
pub(super) fn clean(text: &str, secrets: &[String], cap: usize) -> String {
    let mut text = text.to_owned();
    for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
        text = text.replace(secret.as_str(), "[redacted]");
    }
    let text = saya_types::redact(&text);
    let line = sanitise_prompt_text(&text).replace(['\n', '\t'], " ");
    line.chars().take(cap).collect()
}

fn run(
    server: &ResolvedMcpServer,
    resolver: &dyn SecretResolver,
    stop: &Arc<Stop>,
) -> Result<Offered, String> {
    match super::launch::connect_watched(server, resolver, Some(stop)) {
        Ok(started) => {
            let secrets = started.secrets();
            let tools = started
                .tools()
                .iter()
                .map(|tool| {
                    let description = tool
                        .description
                        .split_once("] ")
                        .map_or(tool.description.as_str(), |(_, rest)| rest);
                    (
                        clean(&tool.tool, &secrets, 128),
                        clean(description, &secrets, DESCRIPTION_CHARS),
                    )
                })
                .collect();
            let dropped = started
                .drops()
                .iter()
                .take(MAX_DROPPED)
                .map(|why| clean(why, &secrets, DESCRIPTION_CHARS))
                .collect();
            Ok(Offered { tools, dropped })
        }
        // A failure can quote the server, and a server can quote its keys.
        Err(error) => Err(clean(
            &error,
            &super::launch::values(server, resolver),
            DESCRIPTION_CHARS,
        )),
    }
}

/// Tests `server` off the session's thread. `stop` ends it early; so does the
/// time limit. The server is stopped before this answers, except a web
/// request already on its way, which its own timeout ends.
pub(crate) async fn test(
    server: ResolvedMcpServer,
    resolver: Box<dyn SecretResolver + Send>,
    stop: Arc<Stop>,
    limit: Duration,
) -> Result<Offered, String> {
    let watched = Arc::clone(&stop);
    let started = tokio::task::spawn_blocking(move || run(&server, &*resolver, &watched));
    tokio::select! {
        ran = started => ran.unwrap_or_else(|_| Err("the test did not finish".to_owned())),
        () = stop.fired() => Err("the test was stopped".to_owned()),
        () = tokio::time::sleep(limit) => {
            stop.fire();
            Err(format!("the server did not finish within {} seconds", limit.as_secs()))
        }
    }
}
