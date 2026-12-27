//! `_saya/setup/*`: first-run setup over the protocol, before any session
//! exists. One operation, two adapters: the plan is the interactive setup's own
//! draft and engine (`crate::setup`), the status is the doctor's own readiness,
//! the probe is setup's consented "ping". A key never crosses here: a plan
//! names the keyring entry, and a host stores the key itself
//! (`saya config key set <name>` with the key on stdin).

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use super::server::Server;
use super::updates::one_line;
use super::wire::{self, BUSY, INTERNAL_ERROR, INVALID_PARAMS, RESOURCE_NOT_FOUND};
use crate::setup::user_ai::UserAiPlan;
use crate::setup::{SetupError, commit_expecting};

/// A plan whose file changed since it was made: the host plans again.
pub(super) const STALE_PLAN: i64 = -32003;
/// Plans kept waiting for `apply`; the oldest is forgotten beyond this.
pub(super) const MAX_PLANS: usize = 4;
/// The one probe's window.
pub(super) const PROBE_SECONDS: u64 = 20;
const MAX_FIELD_CHARS: usize = 2048;

/// What the setup methods remember between calls.
#[derive(Default)]
pub(super) struct SetupState {
    next: u64,
    plans: VecDeque<(String, UserAiPlan)>,
    /// The waiting plans that state web search settings.
    web_search: VecDeque<String>,
    /// The one MCP server test under way.
    mcp_test: Option<(String, Arc<crate::mcp::client::Stop>)>,
    probing: bool,
    /// Model lists kept for ten minutes, per provider and address.
    pub(super) models: super::setup_models::Cache,
}

impl SetupState {
    /// Takes the one probe slot (`probe` and `check` share it); false when taken.
    pub(super) fn begin_probe(&mut self) -> bool {
        !std::mem::replace(&mut self.probing, true)
    }

    /// What a waiting plan would write, without taking the plan.
    pub(super) fn content(&self, plan: &str) -> Option<String> {
        let found = self.plans.iter().find(|(name, _)| name == plan);
        found.map(|(_, planned)| planned.content.clone())
    }

    /// Whether a waiting plan's answer stated web search settings.
    pub(super) fn states_web_search(&self, plan: &str) -> bool {
        self.web_search.iter().any(|name| name == plan)
    }

    /// Whether a waiting plan adds or changes MCP server `name`.
    pub(super) fn sets_mcp(&self, plan: &str, name: &str) -> bool {
        let path = format!("mcp_servers.{name}");
        self.plans
            .iter()
            .filter(|(id, _)| id == plan)
            .flat_map(|(_, planned)| &planned.profile_changes)
            .any(|change| change.path == path && change.after.is_some())
    }

    pub(super) fn end_probe(&mut self) {
        self.probing = false;
    }

    /// Takes the one MCP test slot; false when taken.
    pub(super) fn begin_mcp_test(
        &mut self,
        name: &str,
        stop: &Arc<crate::mcp::client::Stop>,
    ) -> bool {
        if self.mcp_test.is_some() {
            return false;
        }
        self.mcp_test = Some((name.to_owned(), Arc::clone(stop)));
        true
    }

    /// Frees the slot, unless a later test has it by now.
    pub(super) fn end_mcp_test(&mut self, stop: &Arc<crate::mcp::client::Stop>) {
        self.mcp_test.take_if(|(_, held)| Arc::ptr_eq(held, stop));
    }

    /// Stops the test of `name` and frees its slot at once. False when no test
    /// of that server is running.
    pub(super) fn cancel_mcp_test(&mut self, name: &str) -> bool {
        let held = self.mcp_test.take_if(|(tested, _)| tested == name);
        held.inspect(|(_, stop)| stop.fire()).is_some()
    }

    /// Stops a test under way, and everything it started.
    pub(super) fn stop_mcp_test(&self) {
        if let Some((_, stop)) = &self.mcp_test {
            stop.fire();
        }
    }
}

/// A value the host sent as a name, a model or an address: bounded, one line,
/// and nothing the secret redactor would change (a pasted key is refused, not
/// written into a file or echoed back).
pub(super) fn field<'a>(params: &'a Value, name: &str) -> Result<Option<&'a str>, String> {
    let Some(value) = params.get(name) else {
        return Ok(None);
    };
    let text = value
        .as_str()
        .ok_or_else(|| format!("{name} must be a string"))?;
    if text.is_empty()
        || text.chars().count() > MAX_FIELD_CHARS
        || text.chars().any(char::is_control)
    {
        return Err(format!(
            "{name} must be one line of 1 to {MAX_FIELD_CHARS} characters"
        ));
    }
    let key_like = match name {
        "keyName" => looks_like_a_key(text),
        // A model or an API name is often long and mixed: only a key's own
        // prefix gives a pasted key away.
        _ if name.starts_with("ai.") => has_key_prefix(text),
        _ => false,
    };
    if saya_types::redact(text) != text || key_like {
        return Err(format!(
            "{name} looks like a secret; send a name, never a key"
        ));
    }
    Ok(Some(text))
}

/// A keyring entry name is a short label (`anthropic`, `work-openai`). A value
/// that has a provider key's prefix, or is long and mixes letters with digits,
/// is a key pasted into the wrong place: refused before it is written or echoed.
fn looks_like_a_key(text: &str) -> bool {
    let mixed =
        text.chars().any(|c| c.is_ascii_digit()) && text.chars().any(|c| c.is_ascii_alphabetic());
    has_key_prefix(text) || (text.len() >= 32 && mixed)
}

fn has_key_prefix(text: &str) -> bool {
    const PREFIXES: [&str; 6] = ["sk-", "sk_", "gsk_", "xai-", "AIza", "pk-"];
    PREFIXES.iter().any(|prefix| text.starts_with(prefix))
}

pub(super) fn base_url(text: &str) -> Result<(), String> {
    let url = url::Url::parse(text).map_err(|_| "baseUrl must be an absolute URL".to_owned())?;
    let host = url.host_str().is_some_and(|host| !host.is_empty());
    if !matches!(url.scheme(), "http" | "https") || !host {
        return Err("baseUrl must be an http or https URL with a host".to_owned());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("baseUrl must not carry credentials".to_owned());
    }
    Ok(())
}

fn change_rows(plan: &UserAiPlan) -> Vec<Value> {
    let rows = plan
        .changes
        .iter()
        .map(|change| (format!("ai.{}", change.key), &change.before, &change.after));
    let spending = plan.spending.iter().flat_map(|plan| &plan.changes);
    let profiles = (plan.profile_changes.iter().chain(spending))
        .map(|change| (change.path.clone(), &change.before, &change.after));
    rows.chain(profiles)
        .map(|(path, before, after)| {
            let mut row = json!({"path": path, "after": after});
            if let Some(before) = before {
                row["before"] = json!(before);
            }
            row
        })
        .collect()
}

/// A request that is malformed, or names what a host may not change.
pub(super) const BAD_PARAMS: i64 = INVALID_PARAMS;
/// A value the configuration's own checks refuse, or a layer that would
/// override it (`-32002`, with the reason).
pub(super) const REFUSED: i64 = RESOURCE_NOT_FOUND;

/// The code and redacted one line a setup error is answered with.
pub(super) fn refusal(error: &SetupError) -> (i64, String) {
    let words = one_line(&error.to_string());
    let code = match error {
        SetupError::Draft(_) => INVALID_PARAMS,
        SetupError::InvalidResult(_) => REFUSED,
        SetupError::Stale { .. } => STALE_PLAN,
        SetupError::CommitPending { .. } => BUSY,
        _ => INTERNAL_ERROR,
    };
    (code, words)
}

fn refused(id: &Value, error: &SetupError) -> String {
    let (code, words) = refusal(error);
    wire::error(id, code, &words)
}

impl Server {
    pub(super) fn setup_status(self: &Rc<Self>, id: &Value) -> Option<String> {
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let loader = Arc::clone(&server.settings.runtime);
            let home = server.settings.config_home.clone();
            let keys = Arc::clone(&server.settings.keys);
            // The key store may block (a platform prompt): off the session thread.
            let read = move || super::setup_status::status(loader(&home), keys);
            let answer = tokio::task::spawn_blocking(read).await.unwrap_or_else(|_| {
                json!({"configured": false, "keySource": "none",
                       "problems": ["the status could not be read"]})
            });
            reply.send(wire::response(&id, answer)).await;
        });
        None
    }

    pub(super) fn setup_plan(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let home = &self.settings.config_home;
        let (plan, asked) = match super::setup_plan_v2::plan(&self.settings, params) {
            Ok(planned) => planned,
            Err((code, words)) => return Some(wire::error(id, code, &words)),
        };
        let mut state = self.setup.borrow_mut();
        state.next += 1;
        let plan_id = format!("plan-{}", state.next);
        let (file, created) = plan.main_file();
        let mut answer = json!({
            "planId": plan_id,
            "file": home.join(file),
            "created": created,
            "changes": change_rows(&plan),
        });
        let content = plan.content.clone();
        if asked.search {
            state.web_search.push_back(plan_id.clone());
        }
        state.plans.push_back((plan_id, plan));
        while state.plans.len() > MAX_PLANS {
            state.plans.pop_front();
        }
        while state.web_search.len() > MAX_PLANS {
            state.web_search.pop_front();
        }
        let super::setup_plan_v2::Planned { mcp, search } = asked;
        if mcp.is_none() && !search {
            return Some(wire::response(id, answer));
        }
        if let Some(mcp) = &mcp {
            answer["keysNoLongerUsed"] = json!(mcp.unused);
        }
        drop(state);
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let loader = Arc::clone(&server.settings.runtime);
            let home = server.settings.config_home.clone();
            let keys = Arc::clone(&server.settings.keys);
            // Whether a key resolves may ask the platform: off the session thread.
            let read = move || {
                let runtime = loader(&home)?;
                let servers = mcp
                    .map(|mcp| crate::mcp::manage::statements(&runtime, &keys, &content, &mcp.set));
                let search = search.then(|| {
                    let resolver = crate::mcp::manage::resolver(&runtime, &keys);
                    super::setup_web_search::planned_statement(&content, &resolver)
                });
                Ok::<_, String>((servers, search))
            };
            if let Ok(Ok((servers, search))) = tokio::task::spawn_blocking(read).await {
                if let Some(servers) = servers {
                    answer["mcp"] = json!(servers);
                }
                if let Some(search) = search {
                    answer["webSearch"] = search;
                }
                reply.send(wire::response(&id, answer)).await;
            } else {
                let words = "the planned settings could not be described";
                reply.send(wire::error(&id, BUSY, words)).await;
            }
        });
        None
    }

    pub(super) fn setup_apply(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let Some(plan_id) = params.get("planId").and_then(Value::as_str) else {
            return Some(wire::error(id, INVALID_PARAMS, "planId is required"));
        };
        let taken = {
            let mut state = self.setup.borrow_mut();
            let at = state.plans.iter().position(|(name, _)| name == plan_id);
            at.and_then(|at| state.plans.remove(at))
        };
        let Some((_, plan)) = taken else {
            return Some(wire::error(
                id,
                RESOURCE_NOT_FOUND,
                "plan not found: it was applied, replaced or never made",
            ));
        };
        let home = &self.settings.config_home;
        let loader = Arc::clone(&self.settings.runtime);
        let reload = || loader(home).map(|_| ());
        // Whose sign-in goes with this change is known only before it is made.
        let leaving = match loader(home) {
            Ok(runtime) => crate::mcp::manage::leaving_sign_in(&runtime, &plan.content),
            Err(_) => Vec::new(),
        };
        match commit_expecting(home, &plan.setup_plan(), &plan.expected(), reload) {
            Ok(report) => {
                let written: Vec<_> = report.written.iter().map(|file| home.join(file)).collect();
                self.applied(id, json!({ "written": written }), leaving)
            }
            Err(error) => Some(refused(id, &error)),
        }
    }

    pub(super) fn setup_probe(self: &Rc<Self>, id: &Value) -> Option<String> {
        if !self.setup.borrow_mut().begin_probe() {
            return Some(wire::error(id, BUSY, "a probe is already running"));
        }
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let answer = {
                let _slot = ProbeSlot(&server);
                probe(&server).await
            };
            reply.send(wire::response(&id, answer)).await;
        });
        None
    }
}

/// The one probe slot, given back when the probe ends, however it ends.
pub(super) struct ProbeSlot<'a>(pub(super) &'a Server);

impl Drop for ProbeSlot<'_> {
    fn drop(&mut self) {
        self.0.setup.borrow_mut().end_probe();
    }
}

/// One minimal request to the configured provider: the explicit call is the
/// consent. Nothing is sent when nothing is configured.
async fn probe(server: &Rc<Server>) -> Value {
    let settings = &server.settings;
    let runtime = match (settings.runtime)(&settings.config_home) {
        Ok(runtime) => runtime,
        Err(error) => return json!({"ok": false, "code": "other", "message": one_line(&error)}),
    };
    let stated = runtime
        .resolved
        .provenance
        .get("ai.provider")
        .is_some_and(|origin| origin.source != saya_config::SettingSource::Default);
    if !stated {
        let words = "no AI provider is configured yet";
        return json!({"ok": false, "code": "other", "message": words});
    }
    let resolver = saya_config::MapSecretResolver::new(runtime.secret_values.clone())
        .with_key_store(Arc::clone(&settings.keys));
    let timeout = Duration::from_secs(PROBE_SECONDS);
    let (ai, spending) = (&runtime.resolved.ai, &runtime.spending);
    let result = crate::setup::probe_provider::configured(ai, &resolver, timeout, spending).await;
    let code = crate::setup::probe_code::code(result.ok, &result.message, false);
    json!({"ok": result.ok, "code": code, "message": one_line(&result.message)})
}
