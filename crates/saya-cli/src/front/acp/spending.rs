//! Spending over the wire: `_saya/spending/get`, what a plan may change, the
//! notice, and the limit a paused prompt names. Every figure and decision is
//! `crate::spending`'s; this file only states them.

use std::rc::Rc;

use saya_config::{ModelPriceFile, SPENDING_FILE};
use serde_json::{Map, Value, json};

use super::server::{Server, Settings};
use super::setup::{BAD_PARAMS, REFUSED};
use super::wire::{self, BUSY, INVALID_PARAMS};
use crate::commands::coding::PausedAt;
use crate::config::layer_name::layer;
use crate::config::runtime::RuntimeConfig;
use crate::setup::user_spending::SpendingChange;
use crate::spending::settings::SettingsProblem;
use crate::spending::{
    LimitKind, NEAR_PERCENT, SpendingNotice, SpendingReport, Standing, SumReport, Trouble, words,
};

/// The most prices one plan changes.
const MAX_PRICES: usize = 50;

pub(super) fn capability() -> Value {
    json!({
        "version": 1,
        "limits": LimitKind::ALL.map(LimitKind::as_str),
        "nearPercent": NEAR_PERCENT,
        "maxPrices": MAX_PRICES,
        "currency": "USD",
    })
}

fn usd(micros: u64) -> Value {
    json!(micros as f64 / 1_000_000.0)
}

fn sum(sum: &SumReport) -> Value {
    json!({
        "amount": usd(sum.micros()),
        "reported": usd(sum.reported_micros),
        "estimated": usd(sum.estimated_micros),
        "calls": sum.calls,
        "unknownCalls": sum.unknown_calls,
    })
}

const fn state(standing: Standing) -> &'static str {
    match standing {
        Standing::Below => "ok",
        Standing::Near => "near",
        Standing::Reached => "reached",
    }
}

/// Which layer of the configuration decides a limit.
fn decided_by(runtime: &RuntimeConfig, key: &str) -> &'static str {
    let origin = runtime.resolved.provenance.get(key);
    origin.map_or("default", |origin| layer(&origin.source))
}

fn editable(layer: &str) -> bool {
    matches!(layer, "default" | "user")
}

fn answer(runtime: &RuntimeConfig, report: &SpendingReport) -> Value {
    let mut limits = Map::new();
    for kind in LimitKind::ALL {
        let layer = decided_by(runtime, kind.key());
        let mut row = json!({"amount": null, "layer": layer, "editable": editable(layer)});
        if let Some(limit) = report.limits.iter().find(|limit| limit.kind == kind) {
            row["amount"] = usd(limit.limit);
            // Asked about no chat, there is a chat limit and nothing against it.
            if kind != LimitKind::Chat || report.chat.is_some() {
                row["spent"] = usd(limit.spent);
                row["state"] = json!(state(limit.standing));
            }
        }
        limits.insert(kind.as_str().to_owned(), row);
    }
    let unpriced = (report.unpriced.iter()).map(
        |found| json!({"provider": found.provider, "model": found.model, "calls": found.calls}),
    );
    let prices = runtime.resolved.prices.named().map(|(model, price)| {
        json!({
            "model": model,
            "input": price.input_micros_per_mtok.map(usd),
            "output": price.output_micros_per_mtok.map(usd),
            "cachedInput": price.cached_input_micros_per_mtok.map(usd),
        })
    });
    let mut answer = json!({
        "currency": "USD",
        "date": report.date,
        "today": sum(&report.today),
        "month": sum(&report.month),
        "limits": limits,
        "unpricedModels": unpriced.collect::<Vec<_>>(),
        "prices": prices.collect::<Vec<_>>(),
    });
    if let Some(chat) = &report.chat {
        answer["chat"] = sum(chat);
    }
    // What the limits are comes before how whole the record is.
    if let Some(found) = &report.settings {
        answer["problem"] = settings_problem(found);
    } else if let Some(trouble) = report.trouble {
        answer["problem"] = problem(trouble);
    }
    answer
}

fn problem(trouble: Trouble) -> Value {
    json!({"code": trouble.as_str(), "message": words::trouble(trouble)})
}

fn settings_problem(found: &SettingsProblem) -> Value {
    let words = super::client_words::without_commands(&words::settings(found));
    json!({"code": "settings", "message": words})
}

/// The params of `_saya/spending/notice`, without the session's id.
pub(super) fn notice(notice: &SpendingNotice) -> Value {
    let mut params =
        json!({"message": super::client_words::without_commands(&words::notice(notice))});
    match notice {
        SpendingNotice::Near(near) => {
            params["kind"] = json!("near");
            params["limit"] = json!(near.kind.as_str());
            params["amount"] = usd(near.limit);
            params["spent"] = usd(near.spent);
            params["estimated"] = json!(near.estimated);
        }
        SpendingNotice::Unpriced {
            provider,
            model,
            reported,
        } => {
            // Without the figures no price helps, so a client asks for none.
            params["kind"] = json!(if *reported { "noPrice" } else { "noUsage" });
            params["provider"] = json!(provider);
            params["model"] = json!(model);
        }
        SpendingNotice::Trouble(trouble) => {
            params["kind"] = json!("problem");
            params["problem"] = problem(*trouble);
        }
        SpendingNotice::Settings(found) => {
            params["kind"] = json!("problem");
            params["problem"] = settings_problem(found);
        }
    }
    params
}

/// The sentence and the `spending` of a prompt that one of these limits paused;
/// `None` for a job's own ceiling and for every other guard.
pub(super) fn paused(at: &PausedAt) -> Option<(String, Value)> {
    let kind = LimitKind::of_key(&at.key)?;
    let (limit, spent) = (at.value?, at.measured?);
    let row = json!({"limit": kind.as_str(), "amount": usd(limit), "spent": usd(spent)});
    Some((words::reached_plainly(kind, limit, spent), row))
}

type Refusal = (i64, String);

fn bad(words: impl Into<String>) -> Refusal {
    (BAD_PARAMS, words.into())
}

fn amount(value: &Value, what: &str) -> Result<f64, Refusal> {
    value
        .as_f64()
        .ok_or_else(|| bad(format!("{what} must be an amount in US dollars")))
}

fn limits(given: &Value) -> Result<Vec<SpendingChange>, Refusal> {
    let shape = "spending.limits takes chat, day and month, each an amount or null";
    let map = given.as_object().ok_or_else(|| bad(shape))?;
    map.iter()
        .map(|(name, value)| {
            let kind = LimitKind::ALL
                .into_iter()
                .find(|kind| kind.as_str() == name);
            let kind = kind.ok_or_else(|| bad(shape))?;
            let usd = match value {
                Value::Null => None,
                value => Some(amount(value, name)?),
            };
            Ok(SpendingChange::Limit(kind, usd))
        })
        .collect()
}

fn price(given: &Value) -> Result<SpendingChange, Refusal> {
    let shape = "a price takes model, input, output and cachedInput, or model and remove: true";
    let map = given.as_object().ok_or_else(|| bad(shape))?;
    let known = ["model", "input", "output", "cachedInput", "remove"];
    let model = map.get("model").and_then(Value::as_str);
    let Some(model) = model.filter(|_| map.keys().all(|key| known.contains(&key.as_str()))) else {
        return Err(bad(shape));
    };
    if let Some(remove) = map.get("remove") {
        return match remove == &Value::Bool(true) && map.len() == 2 {
            true => Ok(SpendingChange::Price(model.to_owned(), None)),
            false => Err(bad(shape)),
        };
    }
    let of = |name: &str| map.get(name).map(|value| amount(value, name)).transpose();
    let price = ModelPriceFile {
        input_per_mtok: of("input")?,
        output_per_mtok: of("output")?,
        cached_input_per_mtok: of("cachedInput")?,
    };
    Ok(SpendingChange::Price(model.to_owned(), Some(price)))
}

/// What a prompt says that was paused because the limits are not known.
pub(super) fn paused_unread(at: &PausedAt) -> Option<&'static str> {
    (at.key == SPENDING_FILE).then_some(
        "Paused: the file with your spending limits, spending.toml, could not be read. Nothing \
         is lost: repair or remove it and carry on.",
    )
}

/// What a plan's `spending` asks for. A limit a stronger layer than the user's
/// file decides is refused: writing under it would change nothing.
pub(super) fn changes(settings: &Settings, params: &Value) -> Result<Vec<SpendingChange>, Refusal> {
    let Some(given) = params.get("spending") else {
        return Ok(Vec::new());
    };
    let shape = "spending takes limits and prices";
    let map = given
        .as_object()
        .filter(|map| map.keys().all(|key| key == "limits" || key == "prices"))
        .ok_or_else(|| bad(shape))?;
    let mut changes = match map.get("limits") {
        Some(given) => limits(given)?,
        None => Vec::new(),
    };
    if let Some(given) = map.get("prices") {
        let rows = given.as_array().filter(|rows| rows.len() <= MAX_PRICES);
        let rows = rows.ok_or_else(|| {
            bad(format!(
                "spending.prices is a list of at most {MAX_PRICES} prices"
            ))
        })?;
        for row in rows {
            changes.push(price(row)?);
        }
    }
    if changes.is_empty() {
        return Err(bad(shape));
    }
    if let Some(why) = changes.iter().find_map(SpendingChange::invalid) {
        return Err(bad(why));
    }
    let runtime = (settings.runtime)(&settings.config_home)
        .map_err(|why| (BUSY, format!("the configuration could not be read: {why}")))?;
    for change in &changes {
        let key = match change {
            SpendingChange::Limit(kind, _) => kind.key(),
            SpendingChange::Price(..) => "ai.prices",
        };
        let layer = decided_by(&runtime, key);
        if !editable(layer) {
            let words = format!("{key} is set by the {layer} layer; change it there");
            return Err((REFUSED, words));
        }
    }
    Ok(changes)
}

impl Server {
    /// `_saya/spending/get {sessionId?}`: reads, and changes nothing. A chat
    /// need not be open: its id is only looked up in the record.
    pub(super) fn get_spending(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let chat = match params.get("sessionId") {
            None | Some(Value::Null) => None,
            Some(Value::String(chat)) => Some(chat.clone()),
            Some(_) => {
                return Some(wire::error(
                    id,
                    INVALID_PARAMS,
                    "sessionId must be a string",
                ));
            }
        };
        let open = chat
            .as_ref()
            .and_then(|chat| self.sessions.borrow().get(chat).cloned())
            .map(|session| std::sync::Arc::clone(&session.runtime));
        let (server, id) = (Rc::clone(self), id.clone());
        self.answering(id.clone(), None, async move |reply| {
            let loader = std::sync::Arc::clone(&server.settings.runtime);
            let home = server.settings.config_home.clone();
            // The configuration and the record are both on disk: off the
            // session thread.
            let read = tokio::task::spawn_blocking(move || {
                let runtime = loader(&home)?;
                // An open chat may have a limit of its own.
                let spending = open.map_or_else(
                    || runtime.spending.clone(),
                    |session| session.spending.clone(),
                );
                let report = spending.report(chat.as_deref());
                Ok::<_, String>(report.map(|report| answer(&runtime, &report)))
            });
            let frame = match read.await {
                Ok(Ok(Some(answer))) => wire::response(&id, answer),
                Ok(Err(why)) => {
                    let words = format!("the configuration could not be read: {why}");
                    wire::error(&id, BUSY, &super::updates::one_line(&words))
                }
                _ => wire::error(&id, wire::INTERNAL_ERROR, "the spending could not be read"),
            };
            reply.send(frame).await;
        });
        None
    }
}
