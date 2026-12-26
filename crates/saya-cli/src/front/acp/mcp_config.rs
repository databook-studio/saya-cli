//! The configured MCP servers over the wire: `_saya/mcp/list`, the `mcp` part
//! of `_saya/setup/plan`, and `_saya/mcp/test`. The rules are
//! [`crate::mcp::manage`]'s; this maps them to the protocol. Key references
//! cross the wire, never a value.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};

use super::server::{Server, Settings};
use super::setup::{BAD_PARAMS, REFUSED};
use super::updates::one_line;
use super::wire::{self, BUSY, INVALID_PARAMS};
use crate::config::runtime::RuntimeConfig;
use crate::mcp::client::{Failed, Needs, Stop, TEST_SECONDS};
use crate::mcp::manage::{self, Listed, Listing, Unknown};

#[path = "mcp_config/params.rs"]
mod params;

pub(super) use params::changes;

#[cfg(test)]
#[path = "mcp_config_tests.rs"]
mod tests;

pub(super) fn capability() -> Value {
    json!({
        "version": 1,
        "maxConfigured": saya_config::MAX_MCP_SERVERS,
        "testSeconds": TEST_SECONDS,
        "cancelTest": true,
    })
}

type Refusal = (i64, String);

fn bad(message: impl Into<String>) -> Refusal {
    (BAD_PARAMS, message.into())
}

fn loaded(settings: &Settings, cwd: &Path) -> Result<RuntimeConfig, Refusal> {
    (settings.runtime)(cwd).map_err(|why| {
        (
            BUSY,
            one_line(&format!("the configuration could not be read: {why}")),
        )
    })
}

fn row(listed: Listed) -> Value {
    let mut row = listed.statement;
    row["layer"] = json!(listed.layer);
    row["editable"] = json!(listed.editable);
    row["used"] = json!(listed.used);
    if let Some(state) = listed.sign_in {
        row["signInState"] = json!(state);
    }
    if let Some(same) = listed.same_name_as_used {
        row["sameNameAsUsed"] = json!(same);
    }
    row
}

/// The answer of `_saya/mcp/list`.
fn listed(listing: Listing) -> Value {
    let mut answer = json!({
        "servers": listing.servers.into_iter().map(row).collect::<Vec<_>>(),
        "truncated": listing.truncated,
    });
    if let Some(problem) = listing.project_problem {
        answer["projectProblem"] = json!(problem);
    }
    answer
}

fn failed(why: &Failed) -> Value {
    let mut answer = json!({"ok": false, "error": why.words});
    if why.stopped {
        answer["cancelled"] = json!(true);
    }
    if why.timed_out {
        answer["timedOut"] = json!(true);
    }
    if let Some(needs) = why.needs {
        answer["needs"] = json!(match needs {
            Needs::SignIn => "sign-in",
            Needs::Key => "key",
        });
    }
    answer
}

fn unknown(why: Unknown) -> Refusal {
    match why {
        Unknown::Planned(why) => (REFUSED, one_line(&why)),
        Unknown::NoSuchServer => bad("no MCP server with that name"),
        Unknown::Changed => (
            REFUSED,
            "digest is not the one of this server's statement: list it again".to_owned(),
        ),
    }
}

impl Server {
    /// `_saya/mcp/list {cwd?}`: starts and contacts nothing.
    pub(super) fn mcp_list(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let cwd = match params.get("cwd").map(|cwd| cwd.as_str().map(Path::new)) {
            None => None,
            Some(Some(cwd)) if cwd.is_absolute() => Some(cwd.to_path_buf()),
            Some(_) => {
                return Some(wire::error(
                    id,
                    INVALID_PARAMS,
                    "cwd must be an absolute path",
                ));
            }
        };
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let loader = Arc::clone(&server.settings.runtime);
            let home = server.settings.config_home.clone();
            let keys = Arc::clone(&server.settings.keys);
            // The key store may block (a platform prompt): off the session thread.
            let read = move || {
                loader(&home)
                    .map(|runtime| listed(manage::list(&runtime, &keys, cwd.as_deref())))
                    .map_err(|why| one_line(&why))
            };
            let frame = match tokio::task::spawn_blocking(read).await {
                Ok(Ok(answer)) => wire::response(&id, answer),
                Ok(Err(why)) => wire::error(&id, BUSY, &why),
                Err(_) => wire::error(&id, BUSY, "the servers could not be listed"),
            };
            reply.send(frame).await;
        });
        None
    }

    /// `_saya/mcp/cancelTest {name}`: answers `{cancelled}`, false when no test
    /// of that server is running. The next test can start at once.
    pub(super) fn mcp_cancel_test(&self, id: &Value, params: &Value) -> Option<String> {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return Some(wire::error(id, INVALID_PARAMS, "name is required"));
        };
        let cancelled = self.setup.borrow_mut().cancel_mcp_test(name);
        Some(wire::response(id, json!({ "cancelled": cancelled })))
    }

    /// `_saya/mcp/test {planId, name}` or `{name, digest}`: the person's own
    /// press. Starts or contacts that one server, lists its tools, stops it.
    pub(super) fn mcp_test(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let fail = |code: i64, words: &str| Some(wire::error(id, code, words));
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return fail(INVALID_PARAMS, "name is required");
        };
        let content = match params.get("planId") {
            None => None,
            Some(plan) => {
                let state = self.setup.borrow();
                let found = plan.as_str().and_then(|plan| state.content(plan));
                if found.is_none() {
                    return fail(INVALID_PARAMS, "no such plan");
                }
                // Only what that plan's answer stated may be tested through it.
                if !plan.as_str().is_some_and(|plan| state.sets_mcp(plan, name)) {
                    return fail(INVALID_PARAMS, "that plan does not set that server");
                }
                found
            }
        };
        let digest = params.get("digest").and_then(Value::as_str);
        let runtime = match loaded(&self.settings, &self.settings.config_home) {
            Ok(runtime) => runtime,
            Err((code, words)) => return fail(code, &words),
        };
        let keys = Arc::clone(&self.settings.keys);
        let tested = match manage::chosen_for_test(&runtime, content.as_deref(), name, digest) {
            Ok(server) => server,
            Err(why) => {
                let (code, words) = unknown(why);
                return fail(code, &words);
            }
        };
        let stop = Arc::new(Stop::default());
        if !self.setup.borrow_mut().begin_mcp_test(name, &stop) {
            return fail(BUSY, "a test is already running");
        }
        let resolver = manage::resolver(&runtime, &keys);
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let limit = manage::TEST_LIMIT;
            let held = Arc::clone(&stop);
            let ran = crate::mcp::client::test(tested, Box::new(resolver), stop, limit).await;
            server.setup.borrow_mut().end_mcp_test(&held);
            let answer = match ran {
                Ok(offered) => {
                    let tools: Vec<Value> = offered
                        .tools
                        .iter()
                        .map(
                            |(name, description)| json!({"name": name, "description": description}),
                        )
                        .collect();
                    json!({"ok": true, "tools": tools, "dropped": offered.dropped})
                }
                Err(why) => failed(&why),
            };
            reply.send(wire::response(&id, answer)).await;
        });
        None
    }
}
