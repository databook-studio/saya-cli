//! A record of a test's own and a provider that answers from a script.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use saya_agent::{ChatMessage, ChatProvider, ChatRequest, ChatResponse, ProviderError, TokenUsage};
use saya_config::{
    ConfigFile, ConnectionsFile, ResolutionInput, ResolvedConfig, SPENDING_FILE, SpendingSettings,
    resolve,
};

use super::{Policy, Spending, SpendingNotice, Watched};

pub(crate) fn resolved(config: &str) -> ResolvedConfig {
    let (config, spending) = split(config);
    let user = ConfigFile::from_toml(&config).expect("the config parses");
    let spending = SpendingSettings::from_toml(&spending).expect("the settings parse");
    let input = ResolutionInput::new(ConnectionsFile::default());
    resolve(input.with_user(user).with_spending(spending)).expect("the config resolves")
}

/// A folder of the test's own, never the user's.
pub(crate) fn scratch(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "saya-spending-{label}-{}-{next}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("the scratch folder creates");
    root
}

/// `text` without what belongs in `spending.toml`, and that part.
fn split(text: &str) -> (String, String) {
    let mut config: toml::Table = toml::from_str(text).expect("the settings parse");
    let mut spending = toml::Table::new();
    for (table, keys) in [
        ("limits", &["day_cost_usd", "month_cost_usd"][..]),
        ("ai", &["prices"][..]),
    ] {
        let Some(toml::Value::Table(from)) = config.get_mut(table) else {
            continue;
        };
        let moved = keys.iter().filter_map(|key| from.remove_entry(*key));
        spending.insert(table.to_owned(), toml::Value::Table(moved.collect()));
    }
    (config.to_string(), spending.to_string())
}

/// Writes `text` into the two files of `root` that state it.
pub(crate) fn write(root: &std::path::Path, text: &str) {
    let (config, spending) = split(text);
    for (file, text) in [("config.toml", config), (SPENDING_FILE, spending)] {
        std::fs::write(root.join(file), text).expect("the settings write");
    }
}

/// The record in `root` under `config`, whose settings are in files there and
/// are read again when one of them changes.
pub(crate) fn spending(root: &std::path::Path, config: &str) -> Spending {
    write(root, config);
    let file = root.join("config.toml");
    let read = move || {
        let text = std::fs::read_to_string(&file).ok()?;
        let user = ConfigFile::from_toml(&text).ok()?;
        let input = ResolutionInput::new(ConnectionsFile::default()).with_user(user);
        resolve(input).ok().map(|resolved| Policy::of(&resolved))
    };
    let watched = Watched::before_reading(vec![root.join("config.toml")]);
    let policy = read().expect("the config resolves");
    Spending::at(
        Some(&root.join("spending.sqlite3")),
        policy,
        (watched, Arc::new(read)),
        &root.join(SPENDING_FILE),
    )
}

/// Collects what a chat is told.
pub(crate) fn heard(spending: &Spending, chat: &str) -> Arc<Mutex<Vec<SpendingNotice>>> {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&heard);
    spending.chat_opened(
        chat,
        Some(Arc::new(move |notice: &SpendingNotice| {
            kept.lock().unwrap().push(notice.clone());
        })),
    );
    heard
}

/// Answers each request with the next scripted result; the last one repeats.
pub(crate) struct Answers {
    script: Mutex<Vec<Result<Option<TokenUsage>, ProviderError>>>,
    pub(crate) asked: Arc<AtomicU64>,
}

impl Answers {
    pub(crate) fn new(script: Vec<Result<Option<TokenUsage>, ProviderError>>) -> Self {
        Self {
            script: Mutex::new(script),
            asked: Arc::default(),
        }
    }

    /// Every answer reports a cost of `micros`.
    pub(crate) fn costing(micros: u64) -> Self {
        Self::new(vec![Ok(Some(
            TokenUsage::new(10, 5).with_cost_micros(Some(micros)),
        ))])
    }
}

#[async_trait]
impl ChatProvider for Answers {
    fn name(&self) -> &str {
        "scripted"
    }

    async fn complete(&self, _request: ChatRequest) -> Result<ChatResponse, ProviderError> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let next = {
            let mut script = self.script.lock().unwrap();
            match script.len() {
                1 => script[0].clone(),
                _ => script.remove(0),
            }
        };
        next.map(|usage| {
            let mut response = ChatResponse::new(ChatMessage::text("assistant", "answer"));
            response.usage = usage;
            response
        })
    }
}

/// A payer that counts nothing, for a test about the provider itself.
pub(crate) fn nobody() -> super::Payer {
    Spending::default().payer(super::PaidBy::Nobody, super::SpendCall::Main)
}
