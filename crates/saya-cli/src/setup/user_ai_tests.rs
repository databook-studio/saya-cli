//! The `[ai]` change planned against an existing user `config.toml`, and the
//! stale-plan refusal at commit.

use std::fs;
use std::path::PathBuf;

use saya_config::{AiProvider, ConfigFile};

use super::draft::ProviderDraft;
use super::user_ai::{UserAiPlan, plan_edits, wanted};
use super::{SetupError, commit_expecting, pending};

fn dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("saya-user-ai-{}-{label}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn draft(model: &str, base_url: Option<&str>) -> ProviderDraft {
    ProviderDraft {
        provider: AiProvider::Anthropic.into(),
        model: model.into(),
        base_url: base_url.map(str::to_owned),
        api_key_env: None,
        api_key_keyring: Some("anthropic".into()),
        cloud: None,
    }
}

fn plan_user_ai(dir: &std::path::Path, draft: &ProviderDraft) -> Result<UserAiPlan, SetupError> {
    plan_edits(dir, Some(draft), wanted(draft))
}

fn keys(plan: &UserAiPlan) -> Vec<&'static str> {
    plan.changes.iter().map(|change| change.key).collect()
}

#[test]
fn a_missing_file_is_created_with_the_ai_table() {
    let dir = dir("missing");
    let plan = plan_user_ai(&dir, &draft("claude-x", None)).unwrap();
    assert!(plan.created);
    assert_eq!(plan.snapshot, None);
    assert_eq!(keys(&plan), ["provider", "model", "api_key"]);
    let parsed = ConfigFile::from_toml(&plan.content).unwrap();
    let text = toml::to_string(&toml::from_str::<toml::Table>(&plan.content).unwrap()).unwrap();
    assert!(text.contains("keyring = \"anthropic\""), "{text}");
    drop(parsed);
    assert!(!dir.join("config.toml").exists(), "planning writes nothing");
}

#[test]
fn an_existing_file_keeps_every_other_line_and_key() {
    let dir = dir("existing");
    let before = "# my notes\n[limits]\nsession_cost_usd = 3 # keep\n\n[ai]\nprovider = \"openai\"\n\
                  model = \"gpt-4o\"\nsmall_model = \"gpt-mini\"\n\n[tools]\nallow = [\"read\"]\n";
    fs::write(dir.join("config.toml"), before).unwrap();
    let plan = plan_user_ai(&dir, &draft("claude-x", None)).unwrap();
    assert!(!plan.created);
    assert_eq!(plan.snapshot.as_deref(), Some(before.as_bytes()));
    assert_eq!(keys(&plan), ["provider", "model", "api_key"]);
    assert_eq!(plan.changes[0].before.as_deref(), Some("openai"));
    assert_eq!(plan.changes[0].after.as_deref(), Some("anthropic"));
    for kept in [
        "# my notes\n",
        "session_cost_usd = 3 # keep\n",
        "small_model = \"gpt-mini\"\n",
        "[tools]\nallow = [\"read\"]\n",
    ] {
        assert!(
            plan.content.contains(kept),
            "{kept:?} lost in\n{}",
            plan.content
        );
    }
    let table: toml::Table = toml::from_str(&plan.content).unwrap();
    assert_eq!(table["ai"]["model"].as_str(), Some("claude-x"));
    assert_eq!(
        table["ai"]["api_key"]["keyring"].as_str(),
        Some("anthropic")
    );
}

#[test]
fn a_stale_base_url_is_removed_when_the_new_provider_has_none() {
    let dir = dir("base-url");
    let before = "[ai]\nprovider = \"openai_compatible\"\nbase_url = \"http://gw.example/v1\"\n\
                  model = \"m\"\n";
    fs::write(dir.join("config.toml"), before).unwrap();
    let plan = plan_user_ai(&dir, &draft("claude-x", None)).unwrap();
    let removed = plan.changes.iter().find(|c| c.key == "base_url").unwrap();
    assert_eq!(removed.before.as_deref(), Some("http://gw.example/v1"));
    assert_eq!(removed.after, None);
    assert!(!plan.content.contains("base_url"), "{}", plan.content);
}

#[test]
fn a_file_without_an_ai_table_gains_one_after_its_own_bytes() {
    let dir = dir("no-table");
    let before = "[limits]\nsession_cost_usd = 3";
    fs::write(dir.join("config.toml"), before).unwrap();
    let plan = plan_user_ai(&dir, &draft("claude-x", None)).unwrap();
    assert!(
        plan.content.starts_with("[limits]\nsession_cost_usd = 3\n"),
        "{}",
        plan.content
    );
    let table: toml::Table = toml::from_str(&plan.content).unwrap();
    assert_eq!(table["ai"]["provider"].as_str(), Some("anthropic"));
}

#[test]
fn the_same_settings_plan_no_change_and_no_write() {
    let dir = dir("same");
    let first = plan_user_ai(&dir, &draft("claude-x", None)).unwrap();
    fs::write(dir.join("config.toml"), &first.content).unwrap();
    let again = plan_user_ai(&dir, &draft("claude-x", None)).unwrap();
    assert!(again.changes.is_empty(), "{:?}", again.changes);
    assert!(again.setup_plan().writes.is_empty());
}

#[test]
fn a_shape_the_edit_cannot_make_safely_is_refused() {
    let dir = dir("inline");
    fs::write(dir.join("config.toml"), "ai = { provider = \"openai\" }\n").unwrap();
    let error = plan_user_ai(&dir, &draft("claude-x", None)).unwrap_err();
    assert!(matches!(error, SetupError::InvalidResult(_)), "{error}");
}

#[cfg(unix)]
#[test]
fn a_symlinked_config_is_refused() {
    let dir = dir("symlink");
    fs::write(dir.join("real.toml"), "").unwrap();
    std::os::unix::fs::symlink(dir.join("real.toml"), dir.join("config.toml")).unwrap();
    let error = plan_user_ai(&dir, &draft("claude-x", None)).unwrap_err();
    assert!(matches!(error, SetupError::Symlink { .. }), "{error}");
}

#[test]
fn a_commit_refuses_a_file_that_changed_since_the_plan() {
    let dir = dir("stale");
    fs::write(dir.join("config.toml"), "[ai]\nmodel = \"a\"\n").unwrap();
    let plan = plan_user_ai(&dir, &draft("claude-x", None)).unwrap();
    let changed = "[ai]\nmodel = \"edited by hand\"\n";
    fs::write(dir.join("config.toml"), changed).unwrap();
    let expected = [("config.toml", plan.snapshot.as_deref())];
    let error = commit_expecting(&dir, &plan.setup_plan(), &expected, || Ok(())).unwrap_err();
    assert!(matches!(error, SetupError::Stale { .. }), "{error}");
    assert_eq!(
        fs::read_to_string(dir.join("config.toml")).unwrap(),
        changed
    );
    assert!(pending(&dir).unwrap().is_none(), "no marker is left behind");
}

#[test]
fn a_commit_against_the_planned_bytes_publishes_and_reloads() {
    let dir = dir("fresh");
    let plan = plan_user_ai(&dir, &draft("claude-x", None)).unwrap();
    let expected = [("config.toml", plan.snapshot.as_deref())];
    let report = commit_expecting(&dir, &plan.setup_plan(), &expected, || Ok(())).unwrap();
    assert_eq!(report.written, ["config.toml"]);
    assert_eq!(
        fs::read_to_string(dir.join("config.toml")).unwrap(),
        plan.content
    );
}

#[test]
fn a_file_created_since_the_plan_is_stale_too() {
    let dir = dir("appeared");
    let plan = plan_user_ai(&dir, &draft("claude-x", None)).unwrap();
    fs::write(dir.join("config.toml"), "[ai]\nmodel = \"x\"\n").unwrap();
    let expected = [("config.toml", plan.snapshot.as_deref())];
    let error = commit_expecting(&dir, &plan.setup_plan(), &expected, || Ok(())).unwrap_err();
    assert!(matches!(error, SetupError::Stale { .. }), "{error}");
}

#[test]
fn a_config_naming_a_profile_is_planned_against_the_sibling_connections() {
    let dir = dir("profile");
    fs::write(dir.join("config.toml"), "default_profile = \"x\"\n").unwrap();
    fs::write(
        dir.join("connections.toml"),
        "[profiles.x]\ntype = \"sqlite\"\npath = \"x.db\"\n",
    )
    .unwrap();
    let plan = plan_user_ai(&dir, &draft("claude-x", None)).unwrap();
    assert!(plan.content.starts_with("default_profile = \"x\"\n"));
}

#[test]
fn a_config_naming_a_profile_the_connections_lack_is_refused() {
    let dir = dir("profile-missing");
    fs::write(dir.join("config.toml"), "default_profile = \"x\"\n").unwrap();
    let error = plan_user_ai(&dir, &draft("claude-x", None)).unwrap_err();
    assert!(error.to_string().contains("\"x\" was not found"), "{error}");
}

#[test]
fn several_profiles_with_none_chosen_do_not_block_a_plan() {
    let dir = dir("profiles-unchosen");
    fs::write(
        dir.join("connections.toml"),
        "[profiles.a]\ntype = \"sqlite\"\npath = \"a.db\"\n\n[profiles.b]\ntype = \"sqlite\"\npath = \"b.db\"\n",
    )
    .unwrap();
    assert!(plan_user_ai(&dir, &draft("claude-x", None)).is_ok());
}
