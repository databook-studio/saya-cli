//! "Always allow": the user's explicit answer that saves a command prefix as a
//! rule for this project.
//!
//! Only a person's answer to a prompt that offered it writes a rule: the offer
//! is computed here from the call's own command ([`AlwaysAllow::offer`], over
//! the grammar in `saya_config`), shown to the user as the exact prefix, and
//! saved only when the user picks it ([`AlwaysAllow::save`]). The model cannot
//! reach either — it supplies the command that is *judged*, never the answer.
//!
//! The saved rules live in the user's state directory, keyed by project, and
//! are appended to `[permissions] allow` when the configuration loads
//! ([`merge_saved_rules`]). They ride the one matcher, so a deny rule, the
//! vetted command grammar, and the lane's own git-directory guard still decide
//! first; the read-only SQL safety layer is a different door and is untouched.

use std::path::{Path, PathBuf};

use saya_config::{
    CommandRule, CommandRules, SavedRule, SavedRulesStore, always_allow_prefixes, named_paths,
};
use serde_json::Value;

/// The project a launch directory belongs to: the nearest ancestor holding a
/// `.git` entry, else the directory itself.
pub(crate) fn project_root(cwd: &Path) -> PathBuf {
    cwd.ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(cwd)
        .to_path_buf()
}

/// The store of the project `cwd` belongs to, in the user's state directory.
pub(crate) fn store_for(cwd: &Path) -> SavedRulesStore {
    let state = crate::state_path::state_db_path();
    store_in(state.parent().unwrap_or(Path::new(".")), cwd)
}

/// The store of the project `cwd` belongs to, under an explicit state
/// directory: what a host that carries its own state location reads.
pub(crate) fn store_in(state_dir: &Path, cwd: &Path) -> SavedRulesStore {
    SavedRulesStore::for_project(state_dir, &project_root(cwd))
}

/// The store of the project this process was launched in, `None` when the
/// launch directory cannot be read.
pub(crate) fn store_for_launch() -> Option<SavedRulesStore> {
    std::env::current_dir().ok().map(|cwd| store_for(&cwd))
}

/// Appends the project's saved rules to the allow list, and every refused entry
/// to the diagnostics. A rule already stated (by the user layer or an earlier
/// merge) is not added twice.
pub(crate) fn merge_saved_rules(rules: &mut CommandRules, store: &SavedRulesStore) {
    let loaded = store.load();
    rules.diagnostics.extend(loaded.diagnostics);
    for saved in loaded.rules {
        if rules.allow.iter().any(|rule| rule.text() == saved.prefix) {
            continue;
        }
        if let Ok(rule) = CommandRule::parse_saved(&saved.prefix) {
            rules.allow.push(rule);
        }
    }
}

/// What the session's operator needs to offer and record an always-allow.
pub(crate) struct AlwaysAllow {
    store: SavedRulesStore,
    session: String,
    /// The deny rules an offer must not cross (the configured ones and the
    /// session's denied programs) and the allow rules that already cover a
    /// command.
    rules: CommandRules,
    root: PathBuf,
}

impl AlwaysAllow {
    pub(crate) fn new(
        store: SavedRulesStore,
        session: &str,
        rules: &CommandRules,
        denied: &[String],
        root: &Path,
    ) -> Self {
        let mut deny = CommandRules {
            allow: rules.allow.clone(),
            deny: rules.deny.clone(),
            ..Default::default()
        };
        deny.deny.extend(
            denied
                .iter()
                .filter_map(|program| CommandRule::parse(program).ok()),
        );
        Self {
            store,
            session: session.to_owned(),
            rules: deny,
            root: root.to_path_buf(),
        }
    }

    /// The prefixes an always-allow answer would save for this call, or `None`
    /// when the call is not one that may be offered it. A call that names the
    /// sandbox, or a path the read tool refuses or the git directory, is never
    /// offered: the rule would not pre-answer it, or should not.
    pub(crate) fn offer(&self, arguments: &Value) -> Option<Vec<String>> {
        if arguments.get("sandbox") == Some(&Value::Bool(true)) {
            return None;
        }
        let command = arguments.get("command")?.as_str()?;
        let prefixes = always_allow_prefixes(command, &self.rules, Some(&self.root)).ok()?;
        let reaches_protected = named_paths(command).iter().any(|path| {
            saya_harness::workspace::private_path(path)
                || crate::agent::tools::git_write::targets_git_dir(Some(&self.root), path)
        });
        (!reaches_protected).then_some(prefixes)
    }

    /// Saves each prefix the user chose, with when and in which session.
    /// Whether every rule is now in the store (newly saved, or already there).
    pub(crate) fn save(&self, prefixes: &[String]) -> bool {
        let saved_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        prefixes.iter().fold(true, |all, prefix| {
            let rule = SavedRule {
                prefix: prefix.clone(),
                saved_at: saved_at.clone(),
                session: self.session.clone(),
            };
            self.store.save(rule).is_ok() && all
        })
    }
}

#[cfg(test)]
#[path = "always_allow_offer_tests.rs"]
mod offer_tests;

#[cfg(test)]
#[path = "always_allow_tests.rs"]
mod tests;
