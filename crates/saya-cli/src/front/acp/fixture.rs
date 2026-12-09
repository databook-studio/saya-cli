//! A throwaway folder, a scripted provider and the settings that point the
//! server at them: what every session test runs against.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use super::server::Settings;
use crate::GlobalOptions;
use crate::commands::coding::parent_turn_provider::{Reply, Scripted};

pub(super) const MODEL: &str = "acp-test-model";

pub(super) struct Rig {
    pub(super) root: PathBuf,
    pub(super) folder: PathBuf,
    pub(super) provider: Scripted,
    config_home: PathBuf,
}

impl Rig {
    pub(super) fn new(label: &str, script: Vec<Reply>) -> Self {
        let provider = Scripted::start_with_script(script);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("tmp-acp-{label}-{}", std::process::id()));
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
        }
    }

    /// Settings whose runtime talks to the scripted provider, with job records
    /// under `coding` in the rig's root.
    pub(super) fn settings(&self, coding: &str) -> Settings {
        let endpoint = self.provider.endpoint.clone();
        let home = self.config_home.clone();
        Settings {
            runtime: Arc::new(move |cwd| {
                let mut runtime = crate::load_with_sources(
                    &GlobalOptions::default(),
                    cwd,
                    &home,
                    BTreeMap::new(),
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
                Ok(runtime)
            }),
            store: saya_store::SqliteStateStore::new(self.root.join("state.sqlite3")),
            state_root: Some(self.root.join(coding)),
            config_home: self.config_home.clone(),
        }
    }
}
