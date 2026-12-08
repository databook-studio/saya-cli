//! The old turn engine is gone, and nothing names it again.
//!
//! Split from `turn_config_single_home` when PT4 deleted the body: that guard
//! still watches where the moved prompt-config items live, this one watches
//! that the deleted half stays deleted. A file restored from history — the
//! mutation this guard exists for — is named here. Needles are spelled in
//! halves so this file never matches itself.

use std::path::{Path, PathBuf};

const REMOVED: &[&str] = &[
    concat!("interactive/session", "_request.rs"),
    concat!("agent/runtime", ".rs"),
    concat!("agent/runtime", "_budget_tests.rs"),
    concat!("agent/runtime", "_budget_tests"),
    concat!("agent/runtime", "_metrics_tests.rs"),
    concat!("agent/runtime", "_preflight_tests.rs"),
    concat!("agent/runtime", "_preflight_tests"),
    concat!("agent/runtime", "_preflight_second_tests.rs"),
    concat!("agent/runtime", "_tests.rs"),
    concat!("agent/runtime", "_tests"),
    concat!("agent/runtime", "_timer_tests.rs"),
    concat!("agent/runtime", "_timer_tests"),
    concat!("agent/runtime", "/"),
];

/// The names no line in the crate may carry again: the body's module path, its
/// production entry point, and its request entry.
///
/// The old session's own definitions are *not* on this list: their production
/// reader (the engine's advertisement) is gone, but the approval, deny and
/// prompt-facts tests still need each old door's exact shape. They are kept as
/// `#[cfg(test)]`-only fixtures, which `the_old_definitions_are_test_only`
/// pins.
const REMOVED_NAMES: &[&str] = &[
    concat!("agent::", "runtime::"),
    concat!("run_prompt_with", "_sink_and_outcomes"),
    concat!("run_prompt_with", "_sink("),
    concat!("session", "_request::"),
    concat!("interactive/session", "_request.rs"),
];

/// The relative spelling of the body's module path. Only `agent/` files can
/// mean this one by `super::runtime`: `coding::runtime` and `config::runtime`
/// are other modules with the same last segment.
const REMOVED_RELATIVE: &str = concat!("super::", "runtime::");

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The crate-relative spelling of a path: `/` separators, and no `src/`
/// prefix, so a module and its file agree on one name on every host.
fn crate_relative(path: &str) -> String {
    let path = path.replace('\\', "/");
    path.strip_prefix("src/").unwrap_or(&path).to_owned()
}

/// Every first-party source under this crate, tests included: a call site is a
/// statement about the layout too. Yields the crate-relative path and its text.
fn sources() -> Vec<(String, String)> {
    fn walk(directory: &Path, files: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, files);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path);
            }
        }
    }
    let root = crate_root();
    let mut files = Vec::new();
    walk(&root.join("src"), &mut files);
    walk(&root.join("tests"), &mut files);
    files.sort();
    files
        .into_iter()
        .filter_map(|path| {
            let relative = path
                .strip_prefix(&root)
                .ok()?
                .to_string_lossy()
                .into_owned();
            let relative = crate_relative(&relative);
            let text = std::fs::read_to_string(&path).ok()?;
            Some((relative, text))
        })
        .collect()
}

/// A path this crate reads is spelled with `src/` and `/` separators wherever
/// the checkout was made: a Windows separator names the same file, so the
/// `agent/` spelling of the old engine's module is read on every host.
#[test]
fn a_windows_path_is_read_as_its_unix_spelling() {
    assert_eq!(
        crate_relative("src\\agent\\runtime.rs"),
        "agent/runtime.rs",
        "a Windows path names the file the guard reports on"
    );
}

/// The body is gone, and so is every name that pointed at it. A file restored
/// from history (or a comment that still speaks of the request entry) fails
/// here.
#[test]
fn the_old_engine_is_deleted() {
    let root = crate_root();
    let mut offenders: Vec<String> = REMOVED
        .iter()
        .filter(|path| root.join("src").join(path).exists())
        .map(|path| format!("src/{path} still exists"))
        .collect();
    for (path, text) in sources() {
        for (index, line) in text.lines().enumerate() {
            let names_removed = REMOVED_NAMES.iter().any(|name| line.contains(name))
                || (path.starts_with("agent/") && line.contains(REMOVED_RELATIVE));
            if names_removed {
                offenders.push(format!("{path}:{}: {}", index + 1, line.trim()));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "the old turn body, its request entry, its suite and the session's own \
         definitions are deleted, and nothing may name them again ({} \
         offender(s)):\n{}",
        offenders.len(),
        offenders.join("\n")
    );
}

/// The two definitions modules the session once advertised from are deleted
/// with the last surface that read them: neither the files nor a declaration of
/// them may come back.
#[test]
fn the_old_definitions_are_gone() {
    let mod_rs = std::fs::read_to_string(crate_root().join("src/interactive/mod.rs"))
        .expect("the interactive module file reads");
    let mut offenders = Vec::new();
    for name in [
        ["session", "_definitions"].concat(),
        ["session", "_file_definitions"].concat(),
    ] {
        if mod_rs.contains(&format!("mod {name};")) {
            offenders.push(format!("{name} is declared in interactive/mod.rs"));
        }
        if crate_root()
            .join(format!("src/interactive/{name}.rs"))
            .exists()
        {
            offenders.push(format!("src/interactive/{name}.rs exists"));
        }
    }
    assert!(
        offenders.is_empty(),
        "the old session definitions are deleted ({} offender(s)):\n{}",
        offenders.len(),
        offenders.join("\n")
    );
}
