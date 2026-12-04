//! The store: round trip, provenance, bounds, and a file that is not trusted
//! just because it is on disk.

use std::path::{Path, PathBuf};

use super::{MAX_SAVED_RULES, SavedRule, SavedRulesError, SavedRulesStore};

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("tmp-saved-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn rule(prefix: &str) -> SavedRule {
    SavedRule {
        prefix: prefix.to_owned(),
        saved_at: "2026-12-04T10:00:00Z".to_owned(),
        session: "session-1".to_owned(),
    }
}

fn store(dir: &Path, project: &str) -> SavedRulesStore {
    SavedRulesStore::for_project(dir, Path::new(project))
}

#[test]
fn a_saved_rule_round_trips_with_its_provenance() {
    let dir = scratch("roundtrip");
    let store = store(&dir, "/work/a");
    assert_eq!(store.save(rule("cargo test")), Ok(true));
    let loaded = store.load();
    assert_eq!(loaded.rules, vec![rule("cargo test")]);
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
}

#[test]
fn saving_the_same_prefix_twice_keeps_one_rule() {
    let dir = scratch("dedupe");
    let store = store(&dir, "/work/a");
    assert_eq!(store.save(rule("cargo test")), Ok(true));
    assert_eq!(store.save(rule("cargo test")), Ok(false));
    assert_eq!(store.load().rules.len(), 1);
}

#[test]
fn forgetting_removes_exactly_the_named_prefix() {
    let dir = scratch("forget");
    let store = store(&dir, "/work/a");
    store.save(rule("cargo test")).expect("save");
    store.save(rule("git status")).expect("save");
    assert_eq!(store.forget("cargo"), Ok(false));
    assert_eq!(store.forget("cargo test"), Ok(true));
    assert_eq!(store.load().rules, vec![rule("git status")]);
}

#[test]
fn rules_are_per_project() {
    let dir = scratch("projects");
    store(&dir, "/work/a")
        .save(rule("cargo test"))
        .expect("save");
    assert!(store(&dir, "/work/b").load().rules.is_empty());
}

#[test]
fn a_refused_prefix_is_never_written() {
    let dir = scratch("refused");
    let store = store(&dir, "/work/a");
    for prefix in [
        "sh -c",
        "cargo",
        "cargo test && rm x",
        "env cargo",
        "./x test",
    ] {
        assert_eq!(
            store.save(rule(prefix)),
            Err(SavedRulesError::Refused),
            "{prefix}"
        );
    }
    assert!(store.load().rules.is_empty());
}

#[test]
fn the_store_is_bounded() {
    let dir = scratch("bound");
    let store = store(&dir, "/work/a");
    for index in 0..MAX_SAVED_RULES {
        store
            .save(rule(&format!("make t{index}")))
            .expect("within the bound");
    }
    assert_eq!(store.save(rule("make over")), Err(SavedRulesError::Full));
    assert_eq!(store.load().rules.len(), MAX_SAVED_RULES);
}

#[test]
fn a_hand_edited_file_is_vetted_on_load() {
    let dir = scratch("vet");
    let store = store(&dir, "/work/a");
    store.save(rule("cargo test")).expect("save");
    let text = std::fs::read_to_string(store.path()).expect("read");
    let edited = format!(
        "{text}\n[[allow]]\nprefix = \"sh -c\"\nsaved_at = \"x\"\nsession = \"y\"\n\n\
         [[allow]]\nprefix = \"cargo test && rm x\"\nsaved_at = \"x\"\nsession = \"y\"\n"
    );
    std::fs::write(store.path(), edited).expect("write");
    let loaded = store.load();
    assert_eq!(loaded.rules, vec![rule("cargo test")]);
    assert_eq!(loaded.diagnostics.len(), 2, "{:?}", loaded.diagnostics);
}

#[test]
fn an_unreadable_or_foreign_file_grants_nothing() {
    let dir = scratch("foreign");
    let store = store(&dir, "/work/a");
    store.save(rule("cargo test")).expect("save");
    let good = std::fs::read_to_string(store.path()).expect("read");

    std::fs::write(store.path(), "this is not toml [[").expect("write");
    let loaded = store.load();
    assert!(loaded.rules.is_empty());
    assert_eq!(loaded.diagnostics.len(), 1);

    std::fs::write(store.path(), good.replace("/work/a", "/work/other")).expect("write");
    let loaded = store.load();
    assert!(loaded.rules.is_empty(), "a file that names another project");
    assert_eq!(loaded.diagnostics.len(), 1);

    std::fs::write(store.path(), format!("{good}\n#{}", "x".repeat(70_000))).expect("write");
    let loaded = store.load();
    assert!(loaded.rules.is_empty(), "an oversized file");
    assert_eq!(loaded.diagnostics.len(), 1);

    std::fs::write(store.path(), format!("{good}\nunknown = 1\n")).expect("write");
    assert!(store.load().rules.is_empty(), "an unknown key");
}

#[cfg(unix)]
#[test]
fn the_file_is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("mode");
    let store = store(&dir, "/work/a");
    store.save(rule("cargo test")).expect("save");
    let mode = std::fs::metadata(store.path())
        .expect("meta")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_hand_edited_file_over_the_bound_loads_only_the_bound() {
    let dir = scratch("overbound");
    let store = store(&dir, "/work/a");
    store.save(rule("cargo test")).expect("save");
    let mut text = std::fs::read_to_string(store.path()).expect("read");
    for index in 0..MAX_SAVED_RULES {
        text.push_str(&format!(
            "\n[[allow]]\nprefix = \"make t{index}\"\nsaved_at = \"x\"\nsession = \"y\"\n"
        ));
    }
    std::fs::write(store.path(), text).expect("write");
    let loaded = store.load();
    assert_eq!(loaded.rules.len(), MAX_SAVED_RULES);
    assert_eq!(loaded.diagnostics.len(), 1, "{:?}", loaded.diagnostics);
}
