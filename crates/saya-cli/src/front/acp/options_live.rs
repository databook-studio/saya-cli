//! The session provider's live model list for the `model` option: asked in
//! the background when a session opens or its provider changes, kept ten
//! minutes per route, and read synchronously when the options are built. A
//! listing that fails or does not exist leaves the catalogue as the list.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use saya_config::SecretResolver;
use serde_json::{Value, json};

use super::super::session::Session;
use crate::agent::turn_config::effective_ai;
use crate::chat::pick::{FetchSpec, ListedModel, Listing, fetch_models};
use crate::interactive::session::commands::pick_apply::model_source;

const FETCH_SECONDS: u64 = 10;
const CACHE_SECONDS: u64 = 600;
const MAX_CACHED: usize = 16;

/// Where a listing came from: the protocol and the endpoint root.
type Route = (String, String);

thread_local! {
    static CACHE: RefCell<Vec<(Route, Instant, Vec<ListedModel>)>> = const { RefCell::new(Vec::new()) };
}

/// The route the session's provider is on now.
fn route(session: &Session) -> Route {
    let record = session.record.borrow();
    let ai = effective_ai(
        &session.runtime.resolved.ai,
        &record.state.prompt_overrides(),
    );
    let source = model_source(&record.state);
    (
        source.protocol.as_str().to_owned(),
        ai.base_url.unwrap_or_default(),
    )
}

fn cached(route: &Route) -> Option<Vec<ListedModel>> {
    CACHE.with(|cache| {
        cache
            .borrow()
            .iter()
            .find(|(key, at, _)| key == route && at.elapsed() < Duration::from_secs(CACHE_SECONDS))
            .map(|(_, _, rows)| rows.clone())
    })
}

fn remember(route: Route, rows: &[ListedModel]) {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|(key, _, _)| *key != route);
        if cache.len() >= MAX_CACHED {
            cache.remove(0);
        }
        cache.push((route, Instant::now(), rows.to_vec()));
    });
}

impl Session {
    /// `model`'s context window: the declared one, the built-in table's or the
    /// listing's.
    pub(in crate::front::acp) fn window_of(&self, model: &str) -> Option<u64> {
        crate::chat::window_with_listing(&self.runtime, model, &self.live_rows())
    }

    /// Tells the usage meter the window of the model in force.
    pub(in crate::front::acp) fn state_window(&self) {
        let model = self.record.borrow().state.model.clone();
        self.front.set_window(self.window_of(&model));
    }

    /// The live rows, only while they are for the route in force.
    pub(super) fn live_rows(&self) -> Vec<ListedModel> {
        let held = self.live.borrow();
        if held.0 == route(self) {
            held.1.clone()
        } else {
            Vec::new()
        }
    }

    /// What the listing says of one model: reasoning, when it states it.
    pub(super) fn live_reasoning(&self, model: &str) -> Option<bool> {
        self.live_rows()
            .iter()
            .find(|row| row.id == model)
            .and_then(|row| row.reasoning)
    }

    /// Takes the cached list for the route in force, if there is one.
    pub(in crate::front::acp) fn adopt_cached_live(&self) -> bool {
        let route = route(self);
        match cached(&route) {
            Some(rows) => {
                *self.live.borrow_mut() = (route, rows);
                self.state_window();
                true
            }
            None => false,
        }
    }

    /// Adopts the cached list now, else asks for one in the background and
    /// tells the host with a `config_option_update` when it arrives.
    pub(in crate::front::acp) fn prepare_live(self: &Rc<Self>) {
        if self.adopt_cached_live() {
            return;
        }
        let session = Rc::clone(self);
        tokio::task::spawn_local(async move {
            if session.fetch_live().await {
                let options = super::config_options(&session);
                let update =
                    json!({"sessionUpdate": "config_option_update", "configOptions": options});
                session.chunks().send(update).await;
            }
        });
    }

    /// Asks the provider for its list; true when a non-empty list was kept.
    async fn fetch_live(&self) -> bool {
        let route = route(self);
        let (source, overrides) = {
            let record = self.record.borrow();
            (model_source(&record.state), record.state.prompt_overrides())
        };
        let ai = effective_ai(&self.runtime.resolved.ai, &overrides);
        let key = ai
            .api_key
            .as_ref()
            .and_then(|reference| self.runtime.secret_resolver().resolve(reference).ok())
            .map(|secret| secret.expose().to_owned());
        let spec = FetchSpec {
            protocol: source.protocol,
            base_url: ai.base_url,
            key,
            timeout: Duration::from_secs(FETCH_SECONDS),
        };
        let Listing::Listed(rows) = fetch_models(&spec).await else {
            return false;
        };
        if rows.is_empty() {
            return false;
        }
        remember(route.clone(), &rows);
        *self.live.borrow_mut() = (route, rows);
        self.state_window();
        true
    }
}

/// The option row for a model with the facts the listing (else the
/// catalogue) states. A fact neither states is left out.
pub(super) fn row(name: &str, live: Option<&ListedModel>) -> Value {
    let info = saya_config::model_info(name);
    let mut facts = serde_json::Map::new();
    let window = live
        .and_then(|row| row.context_window_tokens)
        .or_else(|| info.and_then(|info| info.context_window_tokens));
    if let Some(tokens) = window {
        facts.insert("contextWindow".into(), json!(tokens));
    }
    let reasoning = live
        .and_then(|row| row.reasoning)
        .or_else(|| info.and_then(|info| info.reasoning_effort));
    if let Some(reasoning) = reasoning {
        facts.insert("reasoning".into(), json!(reasoning));
    }
    let usd = |micros: u64| micros as f64 / 1_000_000.0;
    let price = live.and_then(|row| row.price_micros).or_else(|| {
        let price = info?.price?;
        Some((price.input_micros_per_mtok, price.output_micros_per_mtok))
    });
    if live.and_then(|row| row.chat) == Some(false) {
        facts.insert("chat".into(), json!(false));
    }
    if let Some((input, output)) = price {
        facts.insert("priceIn".into(), json!(usd(input)));
        facts.insert("priceOut".into(), json!(usd(output)));
    }
    if facts.is_empty() {
        return json!({"value": name, "name": name});
    }
    json!({"value": name, "name": name, "_meta": {"saya": facts}})
}

#[cfg(test)]
mod row_tests {
    use super::*;

    #[test]
    fn a_model_that_writes_no_text_says_so_in_its_facts() {
        let listed = ListedModel {
            id: "painter".into(),
            chat: Some(false),
            ..ListedModel::default()
        };
        assert_eq!(
            row("painter", Some(&listed))["_meta"]["saya"]["chat"],
            false
        );
        assert!(row("painter", None).get("_meta").is_none());
    }
}
