//! The headless REPL keeps no last query and no capture, so the
//! receipt actions are explicitly UNAVAILABLE there, never synthesized. The
//! proof runs each receipt command through the REAL per-turn entry
//! (`handle_line_verbatim` — the same parse → apply → `action_outcome` →
//! `emit_action` chain the piped loop and `--turn-file` run) and asserts the
//! turn ends `Errored`, the outcome half pinned for `/report` alone by
//! `report_outcome_tests` (session_loop.rs:1037). The refusal TEXT itself is
//! emitted by `emit_action`'s own private `print!` (session_emit.rs:130),
//! which no in-process seam captures — asserting its bytes would need a
//! production seam, so the outcome through the real entry is the proof here.

use super::*;
use saya_agent::ApprovalPolicy;
use std::path::PathBuf;

use saya_config::{
    AiProvider, ColorChoice, MemoryMode, OutputFormat, ResolvedAi, ResolvedConfig,
    ResolvedHostCommands, ResolvedJobs, ResolvedMemory, ThemeChoice,
};

/// The explicit runtime every interactive test module builds (the
/// session runtime question test pattern): no profile is configured, so
/// the receipt refusals must fire before any connector is ever built.
pub(super) fn receipt_runtime() -> RuntimeConfig {
    RuntimeConfig {
        resolved: ResolvedConfig {
            prices: Default::default(),
            hooks: Default::default(),
            web_search: Default::default(),
            mcp_servers: Default::default(),
            permissions: Default::default(),
            tools: Default::default(),
            coding: Default::default(),
            agents: Default::default(),
            instructions: Default::default(),
            profile_name: None,
            profile: None,
            limits: Default::default(),
            ai: ResolvedAi {
                app_attribution: true,
                provider: AiProvider::Ollama,
                preset: None,
                model: "test-model".into(),
                small_model: None,
                cloud: None,
                api: saya_config::OpenAiApi::Chat,
                base_url: None,
                api_key: None,
                allow_data_sharing: true,
                temperature: 0.0,
                timeout_seconds: 60,
                idle_timeout_seconds: 90,
                request_timeout_seconds: 180,
                stall_timeout_seconds: 120,
                max_output_tokens: None,
                reasoning_effort: None,
                context_byte_budget: 256 * 1024,
                context_window_tokens: None,
                accepts_images: None,
                prices: Default::default(),
                show_thinking: false,
                compaction: saya_config::CompactionMode::Auto,
                compaction_trigger_percent: 50,
                retry_delays_ms: vec![250, 500, 1000],
            },
            max_rows: 100,
            read_only: true,
            candidates: 1,
            jobs: ResolvedJobs::default(),
            query_timeout_seconds: 5,
            output_format: OutputFormat::Text,
            output_color: ColorChoice::Auto,
            ui_theme: ThemeChoice::Auto,
            ui_notifications: true,
            ui_notify_after_seconds: 30,
            ui_update_check: true,
            ui_status_cost: true,
            memory: ResolvedMemory {
                choices: true,
                mode: MemoryMode::Off,
                max_contracts: 5,
                max_claims_per_contract: 12,
                max_context_bytes: 16384,
            },
            host_commands: ResolvedHostCommands::default(),
            session_deny: Default::default(),
            ignored_project_overrides: Vec::new(),
            roles: Default::default(),
            provenance: Default::default(),
            endpoints: Default::default(),
        },
        connections: Default::default(),
        config_path: None,
        connections_path: None,
        cache_scope: PathBuf::from("/tmp/saya-h1-receipts"),
        investigations_root: crate::config::runtime::temp_investigations_root(),
        secret_values: Default::default(),
        spending: Default::default(),
    }
}

/// States the `orchestrator` endpoint a fixture runtime carries when a turn
/// opens a run: the job's proposal binds its roles through that map (the real
/// binary resolves it from `[ai]`), and a runtime with no entry refuses the
/// job as invalid before any turn runs. Stated from `[ai]`, exactly as
/// `resolve_endpoints` synthesizes it, so a fixture states the provider the
/// run is configured with.
pub(super) fn state_orchestrator_endpoint(runtime: &mut RuntimeConfig) {
    let ai = &runtime.resolved.ai;
    runtime.resolved.endpoints.insert(
        saya_config::ORCHESTRATOR_ROLE.to_string(),
        saya_config::ResolvedEndpoint {
            name: saya_config::ORCHESTRATOR_ROLE.to_string(),
            provider: ai.provider,
            preset: None,
            model: ai.model.clone(),
            base_url: ai.base_url.clone(),
            api_key: ai.api_key.clone(),
            api: ai.api,
            description: None,
        },
    );
}

/// Each receipt command, and the save-without-SQL investigation refusal
/// ("the headless REPL has no last query to save from"), ends the turn
/// errored through the real entry — never completed, never a synthesized
/// receipt. A throwaway root with no database profile: the refusals must
/// fire before any connector is ever built.
#[test]
fn headless_turn_over_each_receipt_action_ends_errored() {
    let root = std::env::temp_dir().join(format!("saya-h1-receipts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("the receipt-turn root");
    let runtime = receipt_runtime();
    let store = FsSessionStore::new(root.join("session-store"));
    let state_db = SqliteStateStore::new(PathBuf::new());
    let state = &mut SessionState::new("h1-receipts", None, "test-model");
    let session = &mut SessionRuntime::acquire(
        &runtime,
        Some(&root),
        true,
        None,
        "h1-receipts",
        ApprovalPolicy::Ask,
        &root.join("session-dirs"),
    )
    .expect("the receipt-turn session acquires");
    for line in [
        "/export out.csv",
        "/report out.md",
        "/chart out.png",
        "/explain SELECT 1",
        "/investigation save",
    ] {
        let mut ctx = TurnContext {
            state: &mut *state,
            runtime: std::sync::Arc::new(crate::config::runtime::RuntimeConfig::clone(&runtime)),
            store: &store,
            state_db: &state_db,
            format: RenderFormat::Text,
            terminal: false,
            session: &mut *session,
            trusted_echo: None,
            last_turn: None,
            save_refused: false,
            launch_options: crate::cli::GlobalOptions::default(),
            chat: None,
            prepared: None,
        };
        let outcome = handle_line_verbatim(line, &mut ctx).expect("the turn runs");
        assert!(
            matches!(outcome, TurnOutcome::Errored),
            "{line} must end errored — the receipt is unavailable, never synthesized"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}
