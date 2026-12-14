//! `/reload` re-applies `[ai.roles]` to the live session: a phase that was
//! following its configured role moves to the new one and says so; a phase
//! the user moved by hand stays where they put it.

use super::{ReloadOutcome, reload_runtime};
use crate::cli::GlobalOptions;
use crate::config::reload::{ReloadInputs, build_candidate};
use crate::interactive::SessionState;
use crate::interactive::session::phase::{self, Phase};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "saya-reload-roles-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const POOL: &str = "[ai]\nprovider = 'ollama'\nmodel = 'base'\n\
base_url = 'http://127.0.0.1:11434'\n\
[[ai.endpoints]]\nname = 'b1'\nmodel = 'build-1'\n\
[[ai.endpoints]]\nname = 'b2'\nmodel = 'build-2'\n\
[[ai.endpoints]]\nname = 'b3'\nmodel = 'build-3'\n";

fn write(user: &Path, roles: &str) {
    std::fs::write(user.join("config.toml"), format!("{POOL}{roles}")).unwrap();
}

fn inputs(user: PathBuf, cwd: PathBuf) -> ReloadInputs {
    ReloadInputs {
        options: GlobalOptions::default(),
        cwd,
        user_dir: user,
        process_env: BTreeMap::new(),
    }
}

fn resolver() -> saya_config::MapSecretResolver {
    saya_config::MapSecretResolver::new([])
}

/// A session opened on `[ai.roles] build = "b1"`, and the inputs that re-read
/// the file after `roles` replaces its role table.
fn opened(
    label: &str,
) -> (
    PathBuf,
    ReloadInputs,
    crate::config::runtime::RuntimeConfig,
    SessionState,
) {
    let user = temp_dir(label);
    write(&user, "[ai.roles]\nbuild = 'b1'\n");
    let inputs = inputs(user.clone(), temp_dir("cwd"));
    let old = build_candidate(&inputs).unwrap();
    let mut state = SessionState::new("roles", None, "base");
    phase::open(&mut state, Phase::Build, &old.resolved, &resolver());
    assert_eq!(state.model, "build-1", "the session opens on its role");
    (user, inputs, old, state)
}

fn text_of(outcome: ReloadOutcome) -> String {
    match outcome {
        ReloadOutcome::Reloaded { text, .. } => text,
        ReloadOutcome::Failed(text) => panic!("the reload must succeed, got: {text}"),
    }
}

#[test]
fn a_changed_build_role_moves_the_live_session_and_says_so() {
    let (user, inputs, old, mut state) = opened("moves");
    write(&user, "[ai.roles]\nbuild = 'b2'\n");
    let text = text_of(reload_runtime(&inputs, &old, &mut state));
    assert_eq!(state.model, "build-2");
    assert_eq!(
        state.phase.live.as_ref().map(|e| e.name.as_str()),
        Some("b2")
    );
    assert!(text.contains("build phase: b2, ollama build-2"), "{text}");
}

#[test]
fn a_phase_the_user_moved_by_hand_stays_put() {
    let (user, inputs, old, mut state) = opened("override");
    let b3 = old.resolved.endpoints["b3"].clone();
    phase::choose(&mut state, Phase::Build, Some(&b3), &old.resolved);
    write(&user, "[ai.roles]\nbuild = 'b2'\n");
    let text = text_of(reload_runtime(&inputs, &old, &mut state));
    assert_eq!(state.model, "build-3", "the chat's own choice is kept");
    assert!(!text.contains("build phase:"), "{text}");
}

#[test]
fn removing_the_role_returns_the_phase_to_the_ai_block() {
    let (user, inputs, old, mut state) = opened("removed");
    write(&user, "");
    let text = text_of(reload_runtime(&inputs, &old, &mut state));
    assert_eq!(state.model, "base");
    assert!(state.phase.live.is_none());
    assert!(text.contains("build phase: ollama base"), "{text}");
}

#[test]
fn an_unchanged_role_adds_no_announcement() {
    let (_user, inputs, old, mut state) = opened("same");
    let text = text_of(reload_runtime(&inputs, &old, &mut state));
    assert_eq!(text, "Configuration is unchanged.");
}
