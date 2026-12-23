//! The picker's lists: what is offered, what each row says, what is current.
//!
//! Pure data in, pure data out — the provider's listing arrives as a
//! [`Listing`], already fetched (or not) by the caller — so every rule here is
//! asserted without a socket.

use saya_config::{AiProvider, ListPrice, ModelInfo, PRESETS, models_for};

use crate::setup::cloud_route::CloudChoice;
use crate::slash::SlashCommand;

/// The most entries a list holds. A provider that lists more is cut at this
/// many and the list says so. The filter searches all of them.
pub(crate) const MAX_ENTRIES: usize = 2000;

/// The most rows a view shows at once; the filter still searches every entry
/// held.
pub(crate) const DISPLAY_ENTRIES: usize = 200;

/// The five wire-protocol names, in the order the list offers them first.
const PROTOCOLS: [(&str, &str); 2] = [
    ("ollama", "local models · no key"),
    (
        "openai_compatible",
        "any OpenAI-compatible endpoint · set base_url",
    ),
];

/// Which command a list belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickKind {
    Model,
    Provider,
}

impl PickKind {
    /// The typed command choosing `value` stands for: a pick is exactly this
    /// command, never a second way to change the model or the provider.
    pub(crate) fn command(self, value: &str) -> SlashCommand {
        let value = Some(value.to_owned());
        match self {
            PickKind::Model => SlashCommand::Model(value),
            PickKind::Provider => SlashCommand::Provider(value),
        }
    }

    /// The heading the text form and the pane carry.
    pub(crate) const fn title(self) -> &'static str {
        match self {
            PickKind::Model => "Models",
            PickKind::Provider => "Providers",
        }
    }
}

/// One row: the value the typed command takes, what the row says about it, and
/// whether it is what the session is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PickEntry {
    pub(crate) value: String,
    pub(crate) detail: String,
    pub(crate) current: bool,
}

/// What a picker offers, and the one line (if any) it owes about the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PickList {
    pub(crate) kind: PickKind,
    pub(crate) entries: Vec<PickEntry>,
    pub(crate) note: Option<String>,
}

/// What the provider's own listing answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Listing {
    /// The identifiers it serves, in its order.
    Listed(Vec<ListedModel>),
    /// This protocol has no listing the session can ask: the catalogue is all
    /// there is, which is not a failure.
    Unsupported,
    /// The listing could not be had; the reason is one line.
    Failed(String),
}

/// One model the provider listed: its identifier and, when the listing
/// stated a usable one, its context window in tokens.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ListedModel {
    pub(crate) id: String,
    pub(crate) context_window_tokens: Option<u64>,
    /// Whether the listing says the model reasons, when it says anything.
    pub(crate) reasoning: Option<bool>,
    /// Input and output price in micro-USD per million tokens, when stated.
    pub(crate) price_micros: Option<(u64, u64)>,
    /// `Some(false)` when the listing says the model's output has no text, so
    /// it cannot hold a chat. Otherwise nothing is claimed.
    pub(crate) chat: Option<bool>,
}

impl From<String> for ListedModel {
    fn from(id: String) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }
}

impl From<&str> for ListedModel {
    fn from(id: &str) -> Self {
        id.to_owned().into()
    }
}

/// What decides which catalogue rows apply, and which one is current.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModelSource {
    pub(crate) protocol: AiProvider,
    pub(crate) preset: Option<&'static str>,
    pub(crate) current: String,
}

/// The model list: the catalogue rows for the protocol or preset first, then
/// whatever the provider listed beyond them, cut at [`MAX_ENTRIES`] (a view shows [`DISPLAY_ENTRIES`] at a time).
pub(crate) fn models(source: &ModelSource, listing: Listing) -> PickList {
    let mut entries: Vec<PickEntry> = models_for(source.protocol, source.preset)
        .into_iter()
        .map(|info| row_with(info.id, catalogue_detail(Some(&info)), &source.current))
        .collect();
    let mut note = None;
    match listing {
        Listing::Listed(ids) => {
            for model in ids.into_iter().filter(|model| model.chat != Some(false)) {
                if !entries.iter().any(|entry| entry.value == model.id) {
                    let detail = listed_detail(model.context_window_tokens);
                    entries.push(row_with(&model.id, detail, &source.current));
                }
            }
        }
        Listing::Unsupported => {
            note = Some(format!(
                "{} has no model listing here; showing the catalogue",
                source.preset.unwrap_or(source.protocol.as_str())
            ));
        }
        Listing::Failed(reason) => {
            note = Some(format!(
                "could not list the provider's models ({reason}); showing the catalogue"
            ));
        }
    }
    if entries.len() > MAX_ENTRIES {
        entries.truncate(MAX_ENTRIES);
        note = Some(format!(
            "more than {MAX_ENTRIES} models; the first {MAX_ENTRIES} are searchable, \
             {DISPLAY_ENTRIES} shown at a time"
        ));
    } else if entries.len() > DISPLAY_ENTRIES && note.is_none() {
        note = Some(format!(
            "{} models; {DISPLAY_ENTRIES} shown at a time, type to search all",
            entries.len()
        ));
    }
    PickList {
        kind: PickKind::Model,
        entries,
        note,
    }
}

/// The provider list: the two protocol names no preset covers, then every
/// preset row (which carries the other three), then the three cloud routes, the
/// one the session is on marked.
pub(crate) fn providers(provider: &str, endpoint: Option<&str>) -> PickList {
    let current = current_provider(provider, endpoint);
    let mut entries: Vec<PickEntry> = PROTOCOLS
        .iter()
        .map(|(name, words)| row_with(name, (*words).to_owned(), current))
        .collect();
    for preset in PRESETS.iter().filter(|preset| preset.cloud.is_none()) {
        let detail = format!("{} · key {}", preset.display, preset.key_env);
        entries.push(row_with(preset.name, detail, current));
    }
    // A cloud route needs fields a session switch cannot take: choosing its
    // row opens the questions that write them (`saya setup <route>`).
    for route in CloudChoice::ALL {
        entries.push(row_with(route.name(), route.detail().to_owned(), current));
    }
    PickList {
        kind: PickKind::Provider,
        entries,
        note: None,
    }
}

/// The name the session's provider goes by: a named preset when the session
/// sits on that preset's endpoint, the protocol name otherwise.
fn current_provider<'a>(provider: &'a str, endpoint: Option<&str>) -> &'a str {
    PRESETS
        .iter()
        .filter(|preset| AiProvider::parse(preset.name).is_none())
        .find(|preset| preset.protocol.as_str() == provider && Some(preset.base_url) == endpoint)
        .map_or(provider, |preset| preset.name)
}

fn row_with(value: &str, detail: String, current: &str) -> PickEntry {
    PickEntry {
        value: value.to_owned(),
        detail,
        current: value == current,
    }
}

/// A provider-only row: the window the listing stated, if any, and no price.
fn listed_detail(window: Option<u64>) -> String {
    catalogue_detail_parts(window, None)
}

/// `128K ctx · $2.50/$10.00 per 1M`, each half `unknown` when the catalogue
/// does not state it.
fn catalogue_detail(info: Option<&ModelInfo>) -> String {
    catalogue_detail_parts(
        info.and_then(|info| info.context_window_tokens),
        info.and_then(|info| info.price),
    )
}

fn catalogue_detail_parts(window: Option<u64>, price: Option<ListPrice>) -> String {
    let window = window.map_or_else(
        || "window unknown".to_owned(),
        |tokens| format!("{} ctx", short(tokens)),
    );
    let price = price.map_or_else(
        || "price unknown".to_owned(),
        |price| {
            format!(
                "{}/{} per 1M",
                dollars(price.input_micros_per_mtok),
                dollars(price.output_micros_per_mtok)
            )
        },
    );
    format!("{window} · {price}")
}

/// A token count as `128K` or `1.0M`.
fn short(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_048_576.0)
    } else {
        format!("{}K", tokens / 1000)
    }
}

/// Micro-USD as `$2.50`.
fn dollars(micros: u64) -> String {
    let cents = micros / 10_000;
    format!("${}.{:02}", cents / 100, cents % 100)
}
