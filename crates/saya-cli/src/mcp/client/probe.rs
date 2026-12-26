//! One server started or contacted once, to say what it offers, and stopped
//! with everything it started. Nothing of it reaches a session.

use std::sync::Arc;
use std::time::Duration;

use saya_config::{McpTransport, RemoteMcpServer, ResolvedMcpServer, SecretResolver};

use super::server::FIRST_START;
use super::stop::Stop;
use super::transport::out_of_time;
use crate::agent::tools::shell_policy::sanitise_prompt_text;
use crate::mcp::oauth::SignInFlag;

/// The longest a test runs. A server whose entry states no time of its own may
/// use all of it to start: the first start of many downloads what they run.
pub(crate) const TEST_SECONDS: u64 = 60;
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

/// What a server that could not be used is waiting for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Needs {
    SignIn,
    Key,
}

/// Why a test failed.
#[derive(Debug)]
pub(crate) struct Failed {
    pub(crate) words: String,
    pub(crate) needs: Option<Needs>,
    /// Whether the server is already set to sign in.
    pub(crate) signs_in: bool,
    /// Whether it ran out of time.
    pub(crate) timed_out: bool,
    /// Whether it was ended from outside.
    pub(crate) stopped: bool,
}

impl Failed {
    pub(crate) fn because(words: impl Into<String>) -> Self {
        Self {
            words: words.into(),
            needs: None,
            signs_in: false,
            timed_out: false,
            stopped: false,
        }
    }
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
) -> Result<Offered, Failed> {
    let flag = SignInFlag::default();
    match super::launch::connect_watched(server, resolver, stop, &flag) {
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
        Err(error) => {
            let handed = super::launch::values(server, resolver);
            let words = clean(&error.words, &handed, DESCRIPTION_CHARS);
            Err(Failed {
                needs: match (flag.needed(), flag.refused()) {
                    (true, _) => Some(Needs::SignIn),
                    (_, true) => Some(Needs::Key),
                    _ => None,
                },
                signs_in: flag.needed(),
                timed_out: error.timed_out,
                stopped: false,
                words,
            })
        }
    }
}

/// The remote server, when it is not set to sign in.
fn keyed(server: &ResolvedMcpServer) -> Option<&RemoteMcpServer> {
    match server.transport() {
        McpTransport::Remote(remote) if !remote.oauth() => Some(remote),
        _ => None,
    }
}

/// What a refused server (HTTP 401) wants: a key, unless it says that people
/// sign in to it and it was given none.
async fn told_apart(server: &ResolvedMcpServer, mut failed: Failed) -> Failed {
    let (Some(Needs::Key), Some(remote)) = (failed.needs, keyed(server)) else {
        return failed;
    };
    let authorization = |name: &String| name.eq_ignore_ascii_case("authorization");
    failed.words = if remote.headers().keys().any(authorization) {
        "the server refused the key it was given (HTTP 401)"
    } else if crate::mcp::oauth::offers_sign_in(remote.url()).await {
        failed.needs = Some(Needs::SignIn);
        "the server wants you to sign in (HTTP 401)"
    } else {
        "the server refused the request (HTTP 401): a key is probably missing or wrong"
    }
    .to_owned();
    failed
}

/// Tests `server` off the session's thread. `stop` ends it early; so does the
/// time limit. The server is stopped before this answers, except a web
/// request already on its way, which its own timeout ends.
pub(crate) async fn test(
    server: ResolvedMcpServer,
    resolver: Box<dyn SecretResolver + Send>,
    stop: Arc<Stop>,
    limit: Duration,
) -> Result<Offered, Failed> {
    let server = server.starting_within(limit);
    let watched = Arc::clone(&stop);
    let work = async {
        let tested = server.clone();
        let run = move || run(&tested, &*resolver, &watched);
        match tokio::task::spawn_blocking(run).await {
            Ok(Ok(offered)) => Ok(offered),
            Ok(Err(failed)) => Err(told_apart(&server, failed).await),
            Err(_) => Err(Failed::because("the test did not finish")),
        }
    };
    let stopped = || Failed {
        stopped: true,
        ..Failed::because("the test was stopped")
    };
    tokio::select! {
        // A server that was stopped fails too, in whatever words.
        ran = work => ran.map_err(|why| if stop.stopped() { stopped() } else { why }),
        () = stop.fired() => Err(stopped()),
        () = tokio::time::sleep(limit) => {
            stop.fire();
            let mut words = out_of_time(limit);
            if matches!(server.transport(), McpTransport::Stdio(_)) {
                words = format!("{words}; {FIRST_START}");
            }
            Err(Failed { timed_out: true, ..Failed::because(words) })
        }
    }
}
