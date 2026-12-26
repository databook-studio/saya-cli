//! The spending record and limits a loaded configuration carries, and how the
//! limits are read again while a session runs.
//!
//! What is read again comes from the trusted layers alone: the user's files,
//! the one `--config` names, the environment and the flags. A project's file is
//! not opened for it, so whatever that file says, or fails to say, a limit the
//! person changes is followed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use saya_config::{
    CliOverrides, ConnectionsFile, ProviderKey, ProviderName, ResolutionInput, SPENDING_FILE,
    resolve,
};

use super::runtime::load_with_sources;
use super::sources::{Paths, read_config, read_env_file, read_required_config, users_own_file};
use crate::cli::GlobalOptions;
use crate::spending::{Policy, RECORD_FILE, Reload, Spending, Watched, record_path};

/// What the limits are read from, noted before it is read.
pub(super) struct Source {
    record: Option<PathBuf>,
    file: PathBuf,
    watched: Watched,
    reload: Reload,
}

impl Source {
    pub(super) fn before_reading(
        (options, cwd, user_dir): (&GlobalOptions, &Path, &Path),
        paths: &Paths,
        process: &BTreeMap<String, String>,
        prompted: Option<&'static ProviderKey>,
    ) -> Self {
        let layers = Layers {
            user: paths.user_config.clone(),
            project: (options.trust_project_config && options.config.is_none())
                .then(|| paths.project_config.clone())
                .flatten(),
            options: options.clone(),
            folder: cwd.to_path_buf(),
            process: process.clone(),
            prompted,
        };
        let files = layers.user.iter().chain(options.config.as_ref());
        let files = files.chain(layers.project.as_ref());
        Self {
            record: record_in(process),
            file: user_dir.join(SPENDING_FILE),
            watched: Watched::before_reading(files.cloned().collect()),
            reload: Arc::new(move || layers.policy()),
        }
    }

    pub(super) fn with(self, resolved: &saya_config::ResolvedConfig) -> Spending {
        let policy = Policy::of(resolved);
        let record = self.record.as_deref();
        Spending::at(record, policy, (self.watched, self.reload), &self.file)
    }
}

/// The layers that may say something about spending.
struct Layers {
    user: Option<PathBuf>,
    /// The project's file, only when the person said it is to be trusted.
    project: Option<PathBuf>,
    options: GlobalOptions,
    folder: PathBuf,
    process: BTreeMap<String, String>,
    prompted: Option<&'static ProviderKey>,
}

impl Layers {
    /// The chat's limit and the price beside `[ai] model`. `None` while the
    /// user's own file cannot be read. A second file that cannot be read is
    /// left out: it may lie in the folder, and must not hold up the first.
    fn policy(&self) -> Option<Policy> {
        self.resolved(true).or_else(|| self.resolved(false))
    }

    fn resolved(&self, with_second: bool) -> Option<Policy> {
        let options = &self.options;
        let mut user = read_config(&self.user).ok()?.unwrap_or_default();
        // Which database is chosen says nothing about spending, and a profile
        // that is gone must not hold up a limit.
        user.default_profile = None;
        let mut env_file = match &options.env_file {
            Some(path) => read_env_file(path).ok()?,
            None => BTreeMap::new(),
        };
        let mut process = self.process.clone();
        for env in [&mut env_file, &mut process] {
            env.retain(|name, _| name != "SAYA_PROFILE" && !name.starts_with("SAYA_DB_"));
        }
        let provider = options.provider.as_deref();
        let provider = provider.map(ProviderName::parse_checked).transpose().ok()?;
        let mut input = ResolutionInput::new(ConnectionsFile::default())
            .with_user(user)
            .with_env_file(env_file)
            .with_process_env(process)
            .with_cli(CliOverrides {
                provider,
                prompted_provider: self.prompted,
                model: options.model.clone(),
                trust_project_config: options.trust_project_config,
                ..CliOverrides::default()
            });
        if with_second {
            let second = match &options.config {
                Some(path) => Some(read_required_config(path).ok()?),
                None => read_config(&self.project).ok()?,
            };
            let named = users_own_file(options.config.as_ref(), &self.folder);
            input = input
                .with_project(second.unwrap_or_default())
                .with_named_project_file(named);
        }
        resolve(input).ok().map(|resolved| Policy::of(&resolved))
    }
}

/// The record's place in the environment a configuration is loaded with: beside
/// the state store, as [`record_path`] is in this process's own. `None` when it
/// names no place, and calls are then only counted in memory.
fn record_in(env: &BTreeMap<String, String>) -> Option<PathBuf> {
    let named = |name: &str| env.get(name).map(String::as_str);
    let places = ["SAYA_STATE_DB", "XDG_DATA_HOME", "APPDATA", "HOME"].map(named);
    let [state, xdg, appdata, home] = places;
    places.iter().any(Option::is_some).then(|| {
        crate::state_path::resolve_state_db_path(state, xdg, appdata, home)
            .with_file_name(RECORD_FILE)
    })
}

/// The user's own record and limits, for a call made before a configuration is
/// loaded (setup). The limits of `spending.toml` hold also when the rest cannot
/// be read.
pub(crate) fn of_user() -> Spending {
    let home = super::sources::user_config_dir();
    let env = super::sources::process_env();
    load_with_sources(&GlobalOptions::default(), &home, &home, env).map_or_else(
        |_| {
            let nothing: Reload = Arc::new(|| None);
            let watched = (Watched::default(), nothing);
            let file = home.join(SPENDING_FILE);
            Spending::at(Some(&record_path()), Policy::default(), watched, &file)
        },
        |runtime| runtime.spending,
    )
}

#[cfg(test)]
#[path = "spending_tests.rs"]
mod tests;
