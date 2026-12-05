//! The once-a-day, never-blocking new-version line.
//!
//! Start-up reads a small cache from the state directory: if it names a newer
//! release not yet announced, one quiet line goes to stderr. If the cache is
//! missing or a day old, a detached thread refreshes it with a short timeout,
//! so the answer shows on a later start and nothing here ever waits on the
//! network. Nothing in this module touches a model request.
use super::{
    fetch::{base_url, latest_asset},
    install_kind::{self, InstallKind},
    release::target_triple,
    version,
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
const CHECK_TIMEOUT: Duration = Duration::from_secs(3);
const CACHE_FILE: &str = "update-check.json";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Cache {
    pub checked_at: u64,
    pub latest: Option<String>,
    pub notified: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    pub line: Option<String>,
    pub refresh: bool,
    pub cache: Cache,
}

/// What start-up does with `cache` at time `now` (seconds since the epoch).
pub(crate) fn plan(cache: Option<Cache>, now: u64, current: &str, hint: &str) -> Plan {
    let mut cache = cache.unwrap_or_default();
    let refresh = cache.checked_at == 0
        || cache.checked_at > now
        || now - cache.checked_at >= CHECK_INTERVAL_SECS;
    let news = cache.latest.clone().filter(|latest| {
        version::is_newer(latest, current) && cache.notified.as_ref() != Some(latest)
    });
    let line = news.map(|latest| {
        cache.notified = Some(latest.clone());
        format!("saya {latest} is available (this is {current}). {hint}")
    });
    Plan {
        line,
        refresh,
        cache,
    }
}

/// `SAYA_NO_UPDATE_CHECK`: any value but empty, `0` or `false` turns it off.
pub(crate) fn disabled_by_env(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        let value = value.trim().to_ascii_lowercase();
        !(value.is_empty() || value == "0" || value == "false")
    })
}

/// The two off switches: the config key and the environment variable.
pub(crate) fn allowed(config_enabled: bool, env: Option<&str>) -> bool {
    config_enabled && !disabled_by_env(env)
}

/// Everything start-up needs; tests build one with a fake release endpoint.
pub(crate) struct Startup {
    pub cache_file: PathBuf,
    pub now: u64,
    pub current: String,
    pub base: String,
    pub triple: &'static str,
    pub kind: InstallKind,
}

fn read_cache(path: &Path) -> Option<Cache> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn write_cache(path: &Path, cache: &Cache) {
    if let (Some(dir), Ok(json)) = (path.parent(), serde_json::to_vec(cache)) {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(path, json);
    }
}

/// What start-up found: the news line, if there is one and it is not yet
/// announced, and the background refresh, if one was due. The line counts as
/// announced only when the surface calls [`Begun::acknowledge`] after handing
/// it to the user, so a launch that never shows it announces it next time.
pub(crate) struct Begun {
    pub line: Option<String>,
    /// Tests join it; the launch lets it run detached.
    #[cfg_attr(not(test), allow(dead_code))]
    pub refresh: Option<std::thread::JoinHandle<()>>,
    cache_file: PathBuf,
    announced: Cache,
}

impl Begun {
    /// Record that the line reached the user.
    pub(crate) fn acknowledge(&self) {
        if self.line.is_some() {
            let mut cache = read_cache(&self.cache_file).unwrap_or_else(|| self.announced.clone());
            cache.notified = self.announced.notified.clone();
            write_cache(&self.cache_file, &cache);
        }
    }
}

/// Decide what to say and start the refresh if it is due. Nothing is printed
/// and nothing waits on the network.
pub(crate) fn begin(startup: Startup) -> Begun {
    let hint = match install_kind::upgrade_command(startup.kind) {
        Some(command) => format!("Upgrade with `{command}`."),
        None => "Run `saya update`.".to_owned(),
    };
    let plan = plan(
        read_cache(&startup.cache_file),
        startup.now,
        &startup.current,
        &hint,
    );
    let Startup {
        cache_file,
        now,
        base,
        triple,
        ..
    } = startup;
    let announced = plan.cache;
    let seed = announced.clone();
    let refresh = plan.refresh.then(|| {
        let file = cache_file.clone();
        std::thread::Builder::new()
            .name("update-check".to_owned())
            .spawn(move || {
                let lookup = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map(|runtime| runtime.block_on(latest_asset(&base, triple, CHECK_TIMEOUT)));
                // Merge into whatever is on disk now (the line's acknowledgement
                // may have landed first). A failed look still counts as today's
                // check: no retry storm.
                let mut cache = read_cache(&file).unwrap_or(seed);
                cache.checked_at = now;
                if let Ok(Ok(asset)) = lookup {
                    cache.latest = Some(asset.version);
                }
                write_cache(&file, &cache);
            })
            .ok()
    });
    Begun {
        line: plan.line,
        refresh: refresh.flatten(),
        cache_file,
        announced,
    }
}

/// The interactive start-up hook. `enabled` is the `[ui] update_check`
/// setting; the environment switch can still turn it off.
pub(crate) fn run_at_startup(enabled: bool) -> Option<Begun> {
    let env = std::env::var("SAYA_NO_UPDATE_CHECK").ok();
    if !allowed(enabled, env.as_deref()) {
        return None;
    }
    let (Some(triple), Ok(base), Ok(exe)) = (target_triple(), base_url(), std::env::current_exe())
    else {
        return None;
    };
    let cache_file = crate::state_path::state_db_path().with_file_name(CACHE_FILE);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Some(begin(Startup {
        cache_file,
        now,
        current: env!("CARGO_PKG_VERSION").to_owned(),
        base,
        triple,
        kind: install_kind::classify(&exe),
    }))
}
