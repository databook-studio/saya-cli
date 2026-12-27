//! Signing in to a saved MCP server over the wire: `_saya/mcp/lookUpSignIn`,
//! `signIn`, `cancelSignIn`, `signInAddress` and `signOut`. The sign-in is
//! [`crate::mcp::oauth`]'s, the one the terminal runs; this keeps track of the
//! ones under way. No token, code, `state` or secret is ever in an answer; the
//! address, which carries the `state`, is given only when it is asked for.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value, json};

use super::server::Server;
use super::setup::{BAD_PARAMS, REFUSED};
use super::updates::one_line;
use super::wire::{self, BUSY, INVALID_PARAMS};
use crate::config::runtime::RuntimeConfig;
use crate::mcp::manage::{self, Refusal};
use crate::mcp::oauth::{self, Attempt, Ended, Means};

mod look_up;

pub(super) fn capability() -> Value {
    json!({"version": 1, "seconds": oauth::LOGIN_WAIT.as_secs()})
}

/// The look-ups and sign-ins under way, one for a server at most, and what was
/// looked up.
#[derive(Default)]
pub(super) struct SignIns {
    running: BTreeMap<String, Arc<Attempt>>,
    looked_up: look_up::LookedUp,
}

impl SignIns {
    /// Ends the one for `name`: its server is going.
    pub(super) fn stop_for(&self, name: &str) {
        if let Some(attempt) = self.running.get(name) {
            attempt.stop();
        }
    }

    /// Ends all of them: the connection is closing.
    pub(super) fn stop(&self) {
        for attempt in self.running.values() {
            attempt.stop();
        }
    }
}

/// A server's place among the sign-ins, given back however one ends.
struct Place {
    server: Rc<Server>,
    name: String,
}

impl Drop for Place {
    fn drop(&mut self) {
        self.server.sign_ins.borrow_mut().running.remove(&self.name);
    }
}

fn name(params: &Value) -> Result<&str, (i64, String)> {
    let name = params.get("name").and_then(Value::as_str);
    name.ok_or_else(|| (INVALID_PARAMS, "name is required".to_owned()))
}

fn digest(params: &Value) -> Result<&str, (i64, String)> {
    let digest = params.get("digest").and_then(Value::as_str);
    digest.ok_or_else(|| (INVALID_PARAMS, "digest is required".to_owned()))
}

fn refused(why: Refusal) -> (i64, String) {
    match why {
        Refusal::Invalid(words) => (BAD_PARAMS, one_line(&words)),
        Refusal::Refused(words) => (REFUSED, one_line(&words)),
        // Signing in names no key.
        Refusal::KeyNotOwn { .. } => (REFUSED, "this server cannot be signed in to".to_owned()),
    }
}

fn answer(ended: Ended) -> Value {
    let (reason, words) = match ended {
        Ended::SignedIn => return json!({"ok": true}),
        Ended::Cancelled => ("cancelled", "the sign-in was cancelled".to_owned()),
        Ended::TimedOut => ("timed-out", "the sign-in took too long".to_owned()),
        Ended::Failed(why) => {
            let mut answer =
                json!({"ok": false, "reason": "failed", "error": one_line(&why.words)});
            if why.needs_client {
                answer["needs"] = json!("client-id");
            }
            return answer;
        }
    };
    json!({"ok": false, "reason": reason, "error": words})
}

type Answered = Result<Option<String>, (i64, String)>;

impl Server {
    /// The sign-in requests; `None` for any other method.
    pub(super) fn mcp_signing(
        self: &Rc<Self>,
        id: &Value,
        method: &str,
        params: &Value,
    ) -> Option<Option<String>> {
        let answered = match method {
            "_saya/mcp/lookUpSignIn" => self.look_up_sign_in(id, params),
            "_saya/mcp/signIn" => self.sign_in(id, params),
            "_saya/mcp/cancelSignIn" => self.cancel_sign_in(id, params),
            "_saya/mcp/signInAddress" => self.sign_in_address(id, params),
            "_saya/mcp/signOut" => self.sign_out(id, params),
            _ => return None,
        };
        Some(answered.unwrap_or_else(|(code, words)| Some(wire::error(id, code, &words))))
    }

    fn own_configuration(&self) -> Result<RuntimeConfig, (i64, String)> {
        (self.settings.runtime)(&self.settings.config_home).map_err(|why| {
            let words = format!("the configuration could not be read: {why}");
            (BUSY, one_line(&words))
        })
    }

    fn free(&self, name: &str) -> Result<(), (i64, String)> {
        if self.sign_ins.borrow().running.contains_key(name) {
            let words = "a sign-in to this server is under way";
            return Err((BUSY, words.to_owned()));
        }
        Ok(())
    }

    /// The one place for `name` among those under way.
    fn take_place(self: &Rc<Self>, name: &str) -> Result<(Place, Arc<Attempt>), (i64, String)> {
        self.free(name)?;
        let attempt = Arc::new(Attempt::default());
        let mut all = self.sign_ins.borrow_mut();
        all.running.insert(name.to_owned(), Arc::clone(&attempt));
        let place = Place {
            server: Rc::clone(self),
            name: name.to_owned(),
        };
        Ok((place, attempt))
    }

    /// `_saya/mcp/signIn {name, digest, lookUpId}`: the person's own yes to what
    /// the look-up found. Answers when the sign-in has ended.
    fn sign_in(self: &Rc<Self>, id: &Value, params: &Value) -> Answered {
        let name = name(params)?;
        let digest = digest(params)?;
        let runtime = self.own_configuration()?;
        let server = manage::to_sign_in(&runtime, name, digest).map_err(refused)?;
        self.free(name)?;
        let found = self.looked_up(params, &server)?;
        let (place, attempt) = self.take_place(name)?;
        let host = &self.settings.sign_in;
        let (load, home) = (&self.settings.runtime, &self.settings.config_home);
        let (load, home) = (Arc::clone(load), home.clone());
        let means = Means {
            resolver: Box::new(manage::resolver(&runtime, &self.settings.keys)),
            opener: Arc::clone(&host.opener),
            limit: host.limit,
            still: Box::new(move |server| {
                load(&home).is_ok_and(|now| manage::still_has(&now, server))
            }),
        };
        let id = id.clone();
        self.answering(id.clone(), None, async move |reply| {
            let ended = oauth::attend(found, means, attempt).await;
            // Free before the answer: the next request may be another sign-in.
            drop(place);
            reply.send(wire::response(&id, answer(ended))).await;
        });
        Ok(None)
    }

    /// `_saya/mcp/cancelSignIn {name}` answers `{cancelled}`: false where none
    /// was under way, or it had finished. The sign-in's own answer follows.
    fn cancel_sign_in(&self, id: &Value, params: &Value) -> Answered {
        let name = name(params)?;
        let running = self.sign_ins.borrow().running.get(name).cloned();
        let cancelled = running.is_some_and(|attempt| attempt.stop());
        let answer = json!({"cancelled": cancelled});
        Ok(Some(wire::response(id, answer)))
    }

    /// `_saya/mcp/signInAddress {name}` answers `{url}`, to open by hand where
    /// no browser came up.
    fn sign_in_address(&self, id: &Value, params: &Value) -> Answered {
        let name = name(params)?;
        let running = self.sign_ins.borrow().running.get(name).cloned();
        let url = running
            .and_then(|attempt| attempt.address())
            .ok_or_else(|| {
                let words = "no sign-in to that server is waiting for a browser";
                (REFUSED, words.to_owned())
            })?;
        Ok(Some(wire::response(id, json!({ "url": url }))))
    }

    /// `_saya/mcp/signOut {name}` answers `{signedOut}`: whether there was a
    /// sign-in to forget.
    fn sign_out(self: &Rc<Self>, id: &Value, params: &Value) -> Answered {
        let name = name(params)?.to_owned();
        let runtime = self.own_configuration()?;
        manage::to_sign_out(&runtime, &name).map_err(refused)?;
        self.free(&name)?;
        let keys = Arc::clone(&self.settings.keys);
        let id = id.clone();
        self.answering(id.clone(), None, async move |reply| {
            // The key store may block (a platform prompt): off the session thread.
            let forget = move || {
                let servers = &runtime.resolved.mcp_servers;
                oauth::sign_out(servers, &name, keys, &mut std::io::sink())
            };
            let frame = match tokio::task::spawn_blocking(forget).await {
                Ok(Ok(found)) => wire::response(&id, json!({ "signedOut": found })),
                Ok(Err(why)) => wire::error(&id, REFUSED, &one_line(&why)),
                Err(_) => wire::error(&id, BUSY, "the sign-in could not be forgotten"),
            };
            reply.send(frame).await;
        });
        Ok(None)
    }

    /// Answers an applied plan, forgetting first the sign-ins of the servers it
    /// removed, moved or stopped signing in to.
    pub(super) fn applied(
        self: &Rc<Self>,
        id: &Value,
        mut answer: Value,
        leaving: Vec<String>,
    ) -> Option<String> {
        if leaving.is_empty() {
            return Some(wire::response(id, answer));
        }
        for name in &leaving {
            self.sign_ins.borrow().stop_for(name);
        }
        let keys = Arc::clone(&self.settings.keys);
        let id = id.clone();
        self.answering(id.clone(), None, async move |reply| {
            let asked = leaving.clone();
            // The key store may block (a platform prompt): off the session thread.
            let forget = move || manage::forget(&asked, &keys);
            let done = tokio::task::spawn_blocking(forget).await;
            let done = done.unwrap_or_else(|_| manage::Forgotten {
                names: Vec::new(),
                left: leaving,
            });
            for (key, names) in [("signInsForgotten", done.names), ("signInsLeft", done.left)] {
                if !names.is_empty() {
                    answer[key] = json!(names);
                }
            }
            reply.send(wire::response(&id, answer)).await;
        });
        None
    }
}
