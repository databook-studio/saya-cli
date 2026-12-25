//! Web search over the wire: the row `_saya/setup/status` states, the change
//! `_saya/setup/plan` accepts, and `_saya/websearch/test`.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use saya_config::SecretResolver;
use serde_json::{Value, json};

use super::server::{Server, Settings};
use super::setup::{BAD_PARAMS, PROBE_SECONDS, REFUSED, field};
use super::updates::one_line;
use super::wire::{self, BUSY, INVALID_PARAMS};
use crate::config::runtime::RuntimeConfig;
use crate::setup::user_web_search::WebSearchChange;
use crate::setup::web_search_rules::{self as rules, Chosen, Wanted};

pub(super) fn capability() -> Value {
    json!({"providers": ["searxng", "brave"], "test": true})
}

/// The configured backend for the status answer, or `None` for none.
pub(super) fn status(runtime: &RuntimeConfig, resolver: &dyn SecretResolver) -> Option<Value> {
    let mut row = rules::stated(&runtime.resolved.web_search, resolver)?;
    let (layer, editable) = rules::decided_by(runtime);
    row["layer"] = json!(layer);
    row["editable"] = json!(editable);
    Some(row)
}

fn bad(message: &str) -> (i64, String) {
    (BAD_PARAMS, message.to_owned())
}

fn refused(why: rules::Refusal) -> (i64, String) {
    match why {
        rules::Refusal::Invalid(words) => bad(words),
        rules::Refusal::KeyNotOwn => (
            REFUSED,
            "webSearch would give the search service a key not stored for it (stored ones \
             are named web_search.*): ask the person, then send chosen: true"
                .to_owned(),
        ),
        rules::Refusal::EndpointNotFixed => (
            REFUSED,
            format!(
                "brave has its own address ({}): ask the person before sending the key to \
                 another, then send endpointChosen: true",
                crate::setup::user_web_search::BRAVE_ENDPOINT
            ),
        ),
    }
}

/// What `params.webSearch` asks for, when it asks for anything.
fn parse(given: &Value) -> Result<(Wanted, Chosen), (i64, String)> {
    let shape = "webSearch takes provider, endpoint, keyName, chosen and endpointChosen, \
                 or remove: true";
    let map = given.as_object().ok_or_else(|| bad(shape))?;
    let known = [
        "provider",
        "endpoint",
        "keyName",
        "chosen",
        "endpointChosen",
        "remove",
    ];
    if map.keys().any(|key| !known.contains(&key.as_str())) {
        return Err(bad(shape));
    }
    if let Some(remove) = map.get("remove") {
        if remove != &Value::Bool(true) || map.len() != 1 {
            return Err(bad(shape));
        }
        return Ok((Wanted::Remove, Chosen::default()));
    }
    let flag = |name: &str| match map.get(name) {
        None => Ok(false),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(bad(shape)),
    };
    let chosen = Chosen {
        key: flag("chosen")?,
        endpoint: flag("endpointChosen")?,
    };
    let text = |name: &str| field(given, name).map_err(|why| (BAD_PARAMS, why));
    let wanted = Wanted::Set {
        provider: text("provider")?.unwrap_or_default().to_owned(),
        endpoint: text("endpoint")?.map(str::to_owned),
        key_name: text("keyName")?.map(str::to_owned),
    };
    Ok((wanted, chosen))
}

/// The change a plan asks for, refused where a stronger layer than the user's
/// file decides the table: writing under it would change nothing.
pub(super) fn change(
    settings: &Settings,
    params: &Value,
) -> Result<Option<(WebSearchChange, Chosen)>, (i64, String)> {
    let Some(given) = params.get("webSearch") else {
        return Ok(None);
    };
    let (wanted, chosen) = parse(given)?;
    let change = rules::validated(wanted).map_err(refused)?;
    let runtime = (settings.runtime)(&settings.config_home)
        .map_err(|why| (BUSY, format!("the configuration could not be read: {why}")))?;
    let (layer, editable) = rules::decided_by(&runtime);
    if !editable {
        let words = format!("web_search is set by the {layer} layer; change it there");
        return Err((REFUSED, words));
    }
    Ok(Some((change, chosen)))
}

/// The planned file's search settings, refused if its key would go somewhere
/// the person did not choose.
pub(super) fn permitted(content: &str, chosen: Chosen) -> Result<(), (i64, String)> {
    let after = rules::planned(content).map_err(|why| (BAD_PARAMS, one_line(&why)))?;
    rules::permitted(&after, chosen).map_err(refused)
}

/// What a plan's answer says about web search.
pub(super) fn planned_statement(content: &str, resolver: &dyn SecretResolver) -> Value {
    let after = rules::planned(content).ok();
    let stated = after.and_then(|after| rules::stated(&after, resolver));
    stated.unwrap_or_else(|| json!({"remove": true}))
}

impl Server {
    /// `_saya/websearch/test {planId?}`: the person's own press, one query.
    pub(super) fn web_search_test(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let content = match params.get("planId") {
            None => None,
            Some(plan) => {
                let state = self.setup.borrow();
                let Some(plan) = plan.as_str().filter(|plan| state.content(plan).is_some()) else {
                    return Some(wire::error(id, INVALID_PARAMS, "no such plan"));
                };
                // Only what was stated runs: the plan's own search settings,
                // or, for a plan that states none, the saved ones.
                state
                    .states_web_search(plan)
                    .then(|| state.content(plan))
                    .flatten()
            }
        };
        if !self.setup.borrow_mut().begin_probe() {
            return Some(wire::error(id, BUSY, "a test is already running"));
        }
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let loader = Arc::clone(&server.settings.runtime);
            let home = server.settings.config_home.clone();
            let keys = Arc::clone(&server.settings.keys);
            let handle = tokio::runtime::Handle::current();
            // The key store may block (a platform prompt): off the session thread.
            let ran = tokio::task::spawn_blocking(move || {
                let limit = Duration::from_secs(PROBE_SECONDS);
                handle.block_on(rules::test(loader(&home), content, keys, limit))
            });
            let answer = match ran.await {
                Ok(Ok(results)) => json!({"ok": true, "results": results}),
                Ok(Err(why)) => json!({"ok": false, "error": one_line(&why)}),
                Err(_) => json!({"ok": false, "error": "the test did not finish"}),
            };
            server.setup.borrow_mut().end_probe();
            reply.send(wire::response(&id, answer)).await;
        });
        None
    }
}
