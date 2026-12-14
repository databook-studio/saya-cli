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
use crate::setup::draft::ProviderDraft;
use crate::setup::prompt_provider::{ProviderAsk, provider_choices};
use crate::setup::user_ai::{UserAiPlan, plan_user_ai};
use crate::setup::{CONFIG_FILE, SetupError, commit_expecting};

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
    probing: bool,
    /// Model lists kept for ten minutes, per provider and address.
    pub(super) models: super::setup_models::Cache,
}

impl SetupState {
    /// Takes the one probe slot (`probe` and `check` share it); false when taken.
    pub(super) fn begin_probe(&mut self) -> bool {
        !std::mem::replace(&mut self.probing, true)
    }

    pub(super) fn end_probe(&mut self) {
        self.probing = false;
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
    if saya_types::redact(text) != text || (name == "keyName" && looks_like_a_key(text)) {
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
    const PREFIXES: [&str; 6] = ["sk-", "sk_", "gsk_", "xai-", "AIza", "pk-"];
    let mixed =
        text.chars().any(|c| c.is_ascii_digit()) && text.chars().any(|c| c.is_ascii_alphabetic());
    PREFIXES.iter().any(|prefix| text.starts_with(prefix)) || (text.len() >= 32 && mixed)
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

/// The draft a `_saya/setup/plan` asks for, or why it is refused.
fn draft(params: &Value) -> Result<ProviderDraft, String> {
    let provider = field(params, "provider")?.ok_or("provider is required")?;
    let (name, ask) = provider_choices()
        .into_iter()
        .find(|(name, _)| name.as_str() == provider)
        .ok_or("provider is not one `_saya/setup/providers` offers")?;
    let model = field(params, "model")?.ok_or("model is required")?;
    let key = field(params, "keyName")?;
    let base = match (field(params, "baseUrl")?, ask) {
        (Some(url), _) => Some(url.to_owned()),
        (None, ProviderAsk::Compatible) => {
            return Err("baseUrl is required for this provider".into());
        }
        (None, ProviderAsk::Local(url)) => Some(url.to_owned()),
        (None, ProviderAsk::Cloud(_)) => None,
    };
    if let Some(url) = &base {
        base_url(url)?;
    }
    if key.is_some_and(|name| saya_config::validate_new_key_name(name).is_err()) {
        return Err(
            "keyName must be 1 to 64 characters of letters, digits, '_', '.' or '-'".into(),
        );
    }
    if key.is_none() && matches!(ask, ProviderAsk::Cloud(_)) {
        return Err("keyName is required for this provider".into());
    }
    Ok(ProviderDraft {
        provider: name,
        model: model.to_owned(),
        base_url: base,
        api_key_env: None,
        api_key_keyring: key.map(str::to_owned),
        cloud: None,
    })
}

fn change_rows(plan: &UserAiPlan) -> Vec<Value> {
    plan.changes
        .iter()
        .map(|change| {
            let mut row = json!({"path": format!("ai.{}", change.key), "after": change.after});
            if let Some(before) = &change.before {
                row["before"] = json!(before);
            }
            row
        })
        .collect()
}

fn refused(id: &Value, error: &SetupError) -> String {
    let words = one_line(&error.to_string());
    match error {
        SetupError::Draft(_) => wire::error(id, INVALID_PARAMS, &words),
        SetupError::Stale { .. } => wire::error(id, STALE_PLAN, &words),
        SetupError::CommitPending { .. } => wire::error(id, BUSY, &words),
        _ => wire::error(id, INTERNAL_ERROR, &words),
    }
}

impl Server {
    pub(super) fn setup_status(self: &Rc<Self>, id: &Value) -> Option<String> {
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let loader = Arc::clone(&server.settings.runtime);
            let home = server.settings.config_home.clone();
            let keys = Arc::clone(&server.settings.keys);
            // The key store may block (a platform prompt): off the session thread.
            let read = move || super::setup_status::status(loader(&home), keys);
            let answer = tokio::task::spawn_blocking(read).await.unwrap_or_else(|_| {
                json!({"configured": false, "keySource": "none",
                       "problems": ["the status could not be read"]})
            });
            server.out.send(wire::response(&id, answer)).await;
        });
        None
    }

    pub(super) fn setup_plan(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let draft = match draft(params) {
            Ok(draft) => draft,
            Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
        };
        let home = &self.settings.config_home;
        let plan = match plan_user_ai(home, &draft) {
            Ok(plan) => plan,
            Err(error) => return Some(refused(id, &error)),
        };
        let mut state = self.setup.borrow_mut();
        state.next += 1;
        let plan_id = format!("plan-{}", state.next);
        let answer = json!({
            "planId": plan_id,
            "file": home.join(CONFIG_FILE),
            "created": plan.created,
            "changes": change_rows(&plan),
        });
        state.plans.push_back((plan_id, plan));
        while state.plans.len() > MAX_PLANS {
            state.plans.pop_front();
        }
        Some(wire::response(id, answer))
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
        let expected = [(CONFIG_FILE, plan.snapshot.as_deref())];
        match commit_expecting(home, &plan.setup_plan(), &expected, reload) {
            Ok(report) => {
                let written: Vec<_> = report.written.iter().map(|file| home.join(file)).collect();
                Some(wire::response(id, json!({"written": written})))
            }
            Err(error) => Some(refused(id, &error)),
        }
    }

    pub(super) fn setup_probe(self: &Rc<Self>, id: &Value) -> Option<String> {
        if !self.setup.borrow_mut().begin_probe() {
            return Some(wire::error(id, BUSY, "a probe is already running"));
        }
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let answer = probe(&server).await;
            server.setup.borrow_mut().end_probe();
            server.out.send(wire::response(&id, answer)).await;
        });
        None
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
    let result =
        crate::setup::probe_provider::configured(&runtime.resolved.ai, &resolver, timeout).await;
    let code = crate::setup::probe_code::code(result.ok, &result.message, false);
    json!({"ok": result.ok, "code": code, "message": one_line(&result.message)})
}
