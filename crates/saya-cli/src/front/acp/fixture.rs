//! A throwaway folder, a scripted provider and the settings that point the
//! server at them: what every session test runs against.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use super::server::Settings;
use crate::GlobalOptions;
use crate::commands::coding::parent_turn_provider::{Reply, Scripted};

/// The model name the scripted surface fixture uses, so a request built by
/// either front names the same model.
pub(super) const MODEL: &str = "surface-model";

/// Tests run in parallel inside one process, so a label (or the process id)
/// alone does not name a folder: each rig takes the next number too.
fn unique(label: &str) -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{label}-{}-{number}", std::process::id())
}

/// A folder as the server states it to a host.
pub(super) fn shown(path: &std::path::Path) -> String {
    super::uri::host_path(&path.to_string_lossy(), super::uri::Platform::HOST)
}

/// No test may start a real browser: one that signs in states its own opener.
pub(super) fn no_browser() -> super::server::SignInMeans {
    struct NoBrowser;
    impl crate::mcp::oauth::Opener for NoBrowser {
        fn open(&self, _: &str) -> Result<(), String> {
            Err("no browser in this test".to_owned())
        }
    }
    super::server::SignInMeans {
        opener: Arc::new(NoBrowser),
        limit: std::time::Duration::from_secs(20),
    }
}

pub(super) struct Rig {
    pub(super) root: PathBuf,
    pub(super) folder: PathBuf,
    pub(super) provider: Scripted,
    config_home: PathBuf,
    /// Whether the job state root is created (a workspace) or left absent
    /// (no workspace, as the full-screen surface's fixtures run).
    workspace: bool,
}

impl Rig {
    pub(super) fn new(label: &str, script: Vec<Reply>) -> Self {
        // Outside the checkout: a job's state must not sit inside a repository.
        let base = std::env::temp_dir().join(format!("saya-acp-{}", unique(label)));
        Self::at(base, script, true)
    }

    /// A rig inside the checkout's `target`, with no state root: no workspace, as
    /// the full-screen surface's own fixtures run.
    pub(super) fn in_checkout(label: &str, script: Vec<Reply>) -> Self {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("tmp-acp-{}", unique(label)));
        Self::at(base, script, false)
    }

    fn at(root: PathBuf, script: Vec<Reply>, workspace: bool) -> Self {
        let provider = Scripted::start_with_script(script);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("the rig root creates");
        let root = root.canonicalize().expect("the rig root resolves");
        let folder = root.join("repo");
        fs::create_dir(&folder).expect("the rig folder creates");
        let config_home = root.join("config");
        fs::create_dir_all(&config_home).expect("the rig config home creates");
        Self {
            root,
            folder,
            provider,
            config_home,
            workspace,
        }
    }

    pub(super) fn config_home(&self) -> &std::path::Path {
        &self.config_home
    }

    /// A file in the rig's config home: what the user's own `config.toml` or
    /// `connections.toml` would hold.
    pub(super) fn write_config(&self, name: &str, text: &str) {
        fs::write(self.config_home.join(name), text).expect("the rig config file writes");
    }

    /// Adds `text` to a file in the rig's config home (created when absent).
    pub(super) fn append_config(&self, name: &str, text: &str) {
        let path = self.config_home.join(name);
        let mut body = fs::read_to_string(&path).unwrap_or_default();
        body.push('\n');
        body.push_str(text);
        fs::write(path, body).expect("the rig config file writes");
    }

    /// A skill in the rig's config home, as the user's own `skills/` folder
    /// would hold it.
    pub(super) fn write_config_skill(&self, name: &str, body: &str) {
        let dir = self.config_home.join("skills").join(name);
        fs::create_dir_all(&dir).expect("the skill folder creates");
        fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: about {name}\n---\n{body}\n"),
        )
        .expect("the skill writes");
    }

    /// Settings whose runtime talks to the scripted provider, with job records
    /// under `coding` in the rig's root.
    pub(super) fn settings(&self, coding: &str) -> Settings {
        self.settings_denying(coding, &[])
    }

    /// The same, with `deny` command rules in force.
    pub(super) fn settings_denying(&self, coding: &str, deny: &[&str]) -> Settings {
        let deny: Vec<String> = deny.iter().map(|rule| (*rule).to_owned()).collect();
        // The state root must exist: a folder is only a workspace when it can
        // be told apart from it.
        let state = self.root.join(coding);
        if self.workspace {
            fs::create_dir_all(&state).expect("the state root creates");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&state, fs::Permissions::from_mode(0o700))
                    .expect("the state root is private");
            }
        }
        let endpoint = self.provider.endpoint.clone();
        let home = self.config_home.clone();
        Settings {
            runtime: Arc::new(move |cwd| {
                let mut runtime = crate::load_with_sources(
                    &GlobalOptions::default(),
                    cwd,
                    &home,
                    // Beside the state store of this test process's scratch home.
                    BTreeMap::from([(
                        "SAYA_STATE_DB".to_owned(),
                        crate::state_path::state_db_path().display().to_string(),
                    )]),
                )
                .map_err(|error| error.to_string())?;
                let ai = &mut runtime.resolved.ai;
                ai.provider = saya_config::AiProvider::OpenaiCompatible;
                ai.model = MODEL.into();
                ai.base_url = Some(endpoint.clone());
                ai.api_key = None;
                ai.retry_delays_ms.clear();
                ai.timeout_seconds = 10;
                ai.idle_timeout_seconds = 10;
                ai.max_output_tokens = Some(4096);
                ai.context_window_tokens = Some(128_000);
                let effective = runtime
                    .resolved
                    .endpoints
                    .get_mut(saya_config::ORCHESTRATOR_ROLE)
                    .expect("the runtime resolves an orchestrator endpoint");
                effective.provider = saya_config::AiProvider::OpenaiCompatible;
                effective.base_url = Some(endpoint.clone());
                effective.api_key = None;
                for rule in &deny {
                    let rule = saya_config::CommandRule::parse(rule).map_err(|e| e.to_string())?;
                    runtime.resolved.permissions.rules.deny.push(rule);
                }
                Ok(runtime)
            }),
            store: saya_store::SqliteStateStore::new(self.root.join("state.sqlite3")),
            state_root: Some(self.root.join(coding)),
            session_dir: self.root.join("sessions"),
            config_home: self.config_home.clone(),
            keys: Arc::new(saya_config::MemoryKeyStore::new()),
            sign_in: no_browser(),
            close_wait: super::server::CLOSE_WAIT,
            close_gate: None,
            holds: None,
        }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
