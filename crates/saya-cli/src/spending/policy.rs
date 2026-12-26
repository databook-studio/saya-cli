//! The limits and prices in force, read again when the person changes them.
//!
//! The person may raise a limit from another window: the app writes the same
//! files a running terminal reads. So the files are looked at before each
//! request, and read again only when one of them changed.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use saya_config::{PriceBook, ResolvedAi, ResolvedConfig};

use super::settings::{self, Settings, SettingsProblem};

/// What is configured about spending.
#[derive(Debug, Clone, Default)]
pub(crate) struct Policy {
    pub(super) chat: Option<u64>,
    pub(super) day: Option<u64>,
    pub(super) month: Option<u64>,
    pub(super) prices: PriceBook,
    /// What is wrong with the file of the limits, when something is.
    pub(super) problem: Option<SettingsProblem>,
    /// The endpoint `[ai]` names, which its one price belongs to.
    route: Option<Route>,
}

/// An endpoint, for telling whether two settings mean the same one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Route {
    provider: &'static str,
    preset: Option<&'static str>,
    base_url: Option<String>,
}

impl Route {
    pub(super) fn of(ai: &ResolvedAi) -> Self {
        Self {
            provider: ai.provider.as_str(),
            preset: ai.preset,
            base_url: ai.base_url.clone(),
        }
    }
}

impl Policy {
    /// The part `config.toml` states: the limit of a chat, and the price
    /// beside `[ai] model`.
    pub(crate) fn of(resolved: &ResolvedConfig) -> Self {
        Self {
            chat: crate::agent::limits::chat_cost_micros(resolved),
            prices: resolved.prices.clone(),
            route: Some(Route::of(&resolved.ai)),
            ..Self::default()
        }
    }

    /// The same with what `spending.toml` states.
    fn with(&self, settings: &Settings) -> Self {
        let stated = &settings.stated;
        Self {
            chat: self.chat,
            day: stated.day_cost_micros,
            month: stated.month_cost_micros,
            prices: self.prices.with_named(&stated.prices),
            problem: settings.problem.clone(),
            route: self.route.clone(),
        }
    }

    pub(super) fn is_ai_route(&self, route: &Route) -> bool {
        self.route.as_ref() == Some(route)
    }
}

/// Reads the `config.toml` part again; `None` while it cannot be read.
pub(crate) type Reload = Arc<dyn Fn() -> Option<Policy> + Send + Sync>;

/// What tells one version of a file from another without reading it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stamp {
    modified: Option<SystemTime>,
    bytes: u64,
    #[cfg(unix)]
    inode: u64,
}

pub(super) fn stamp(path: &Path) -> Option<Stamp> {
    let found = std::fs::metadata(path).ok()?;
    Some(Stamp {
        modified: found.modified().ok(),
        bytes: found.len(),
        #[cfg(unix)]
        inode: std::os::unix::fs::MetadataExt::ino(&found),
    })
}

/// The files a policy came from, as they were before they were read: a change
/// made while they were being read is then seen as one.
#[derive(Debug, Clone, Default)]
pub(crate) struct Watched {
    paths: Vec<PathBuf>,
    seen: Vec<Option<Stamp>>,
}

impl Watched {
    pub(crate) fn before_reading(paths: Vec<PathBuf>) -> Self {
        let seen = paths.iter().map(|path| stamp(path)).collect();
        Self { paths, seen }
    }

    /// The files as they are, when they are not as they were last read. The
    /// caller keeps it once they were read well: until then the change is still
    /// one to follow.
    fn changed(&self) -> Option<Self> {
        let now = Self::before_reading(self.paths.clone());
        (now.seen != self.seen).then_some(now)
    }
}

struct State {
    watched: Watched,
    configured: Policy,
    settings: Settings,
    in_force: Arc<Policy>,
}

pub(super) struct LivePolicy {
    state: Mutex<State>,
    /// The person's `spending.toml`.
    file: PathBuf,
    reload: Reload,
}

impl LivePolicy {
    pub(super) fn new(configured: Policy, watched: Watched, reload: Reload, file: &Path) -> Self {
        let settings = settings::read(file);
        let in_force = Arc::new(configured.with(&settings));
        Self {
            state: Mutex::new(State {
                watched,
                configured,
                settings,
                in_force,
            }),
            file: file.to_owned(),
            reload,
        }
    }

    pub(super) fn file(&self) -> &Path {
        &self.file
    }

    /// The policy in force now. A file that cannot be read, or does not parse,
    /// leaves what it said before in force: a half-saved file lifts no limit.
    pub(super) fn current(&self) -> Arc<Policy> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let mut moved = false;
        if let Some(now) = state.watched.changed()
            && let Some(configured) = (self.reload)()
        {
            state.watched = now;
            state.configured = configured;
            moved = true;
        }
        let settings = settings::read(&self.file);
        if !Arc::ptr_eq(&settings.stated, &state.settings.stated)
            || settings.problem != state.settings.problem
        {
            state.settings = settings;
            moved = true;
        }
        if moved {
            state.in_force = Arc::new(state.configured.with(&state.settings));
        }
        Arc::clone(&state.in_force)
    }
}
