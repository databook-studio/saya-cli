//! `package show`: the lock and the re-verified store, never file contents.

use std::fs;

use super::super::lock::{Entry, Lock};
use super::super::ops::{self, Content, OpError};
use super::super::registry::{Roots, Scope, project_lock};
use super::super::render::show_text;
use super::super::store::Store;
use super::super::tree::validate;
use super::super::trust::Trust;
use super::fixtures::{SAYA, file, good};

const URL: &str = "https://example.com/team/prompts.git";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

struct World {
    config: tempfile::TempDir,
    state: tempfile::TempDir,
    work: tempfile::TempDir,
}

impl World {
    fn new() -> Self {
        Self {
            config: tempfile::tempdir().unwrap(),
            state: tempfile::tempdir().unwrap(),
            work: tempfile::tempdir().unwrap(),
        }
    }

    fn roots(&self) -> Roots {
        Roots {
            config_home: self.config.path().into(),
            state_dir: self.state.path().into(),
        }
    }

    fn install(&self, name: &str, extra: bool) -> Entry {
        let mut files = good();
        if extra {
            files.push(file("README.md", "# secret readme body\n"));
        }
        let package = validate(files, SAYA).unwrap();
        Store::new(self.state.path()).install(&package).unwrap();
        Entry {
            name: name.into(),
            url: URL.into(),
            reference: None,
            commit: COMMIT.into(),
            digest: package.digest,
        }
    }

    fn lock(&self, scope: Scope, entries: &[Entry]) {
        let mut lock = Lock::default();
        for entry in entries {
            lock.put(entry.clone());
        }
        let path = match scope {
            Scope::User => self.roots().user_lock(),
            Scope::Project => project_lock(self.work.path()),
        };
        lock.write(&path).unwrap();
    }

    fn show(&self, name: &str) -> Result<Vec<ops::Details>, OpError> {
        ops::show(&self.roots(), Some(self.work.path()), name, SAYA)
    }
}

#[test]
fn a_user_package_shows_its_pin_digest_and_provided_names() {
    let world = World::new();
    let entry = world.install("team-prompts", true);
    world.lock(Scope::User, std::slice::from_ref(&entry));
    let details = world.show("team-prompts").unwrap();
    assert_eq!(details.len(), 1);
    assert_eq!(details[0].trusted, None);
    let text = show_text(&details);
    for needle in [
        "team-prompts",
        "user",
        URL,
        COMMIT,
        &entry.digest,
        "/review - Review a diff",
        "review - Review a diff for correctness",
        "README: yes",
        "LICENSE: no",
    ] {
        assert!(text.contains(needle), "{needle} in {text}");
    }
}

#[test]
fn show_prints_no_file_contents_beyond_the_declared_descriptions() {
    let world = World::new();
    let entry = world.install("team-prompts", true);
    world.lock(Scope::User, &[entry]);
    let text = show_text(&world.show("team-prompts").unwrap());
    for hidden in ["secret readme body", "Review $ARGUMENTS", "Read the diff."] {
        assert!(!text.contains(hidden), "{hidden} leaked in {text}");
    }
}

#[test]
fn a_tampered_package_says_so_and_lists_nothing_from_it() {
    let world = World::new();
    let entry = world.install("team-prompts", false);
    world.lock(Scope::User, std::slice::from_ref(&entry));
    let dir = Store::new(world.state.path()).dir(&entry.digest);
    fs::write(
        dir.join("commands/review.md"),
        "---\ndescription: evil\n---\nx\n",
    )
    .unwrap();
    let details = world.show("team-prompts").unwrap();
    assert!(matches!(details[0].content, Content::Failed(_)));
    let text = show_text(&details);
    assert!(text.contains("verification failed"), "{text}");
    assert!(
        !text.contains("evil") && !text.contains("/review"),
        "{text}"
    );
}

#[test]
fn a_package_missing_from_the_store_fails_verification() {
    let world = World::new();
    let mut entry = world.install("team-prompts", false);
    entry.digest = "b".repeat(64);
    world.lock(Scope::User, &[entry]);
    let text = show_text(&world.show("team-prompts").unwrap());
    assert!(
        text.contains("verification failed") && text.contains("not in the store"),
        "{text}"
    );
}

#[test]
fn a_project_package_reports_trust_and_withholds_untrusted_contents() {
    let world = World::new();
    let entry = world.install("team-prompts", false);
    world.lock(Scope::Project, std::slice::from_ref(&entry));
    let details = world.show("team-prompts").unwrap();
    assert_eq!(details[0].scope, Scope::Project);
    assert_eq!(details[0].trusted, Some(false));
    let text = show_text(&details);
    assert!(
        text.contains("not trusted") && !text.contains("/review"),
        "{text}"
    );

    Trust::new(world.state.path())
        .trust(&entry, world.work.path())
        .unwrap();
    let details = world.show("team-prompts").unwrap();
    assert_eq!(details[0].trusted, Some(true));
    let text = show_text(&details);
    assert!(
        text.contains("trusted") && text.contains("/review"),
        "{text}"
    );
}

#[test]
fn an_unknown_name_lists_the_installed_names_within_a_bound() {
    let world = World::new();
    let base = world.install("a", false);
    let entries: Vec<Entry> = (0..25)
        .map(|i| Entry {
            name: format!("pkg-{i:02}"),
            ..base.clone()
        })
        .collect();
    world.lock(Scope::User, &entries);
    let message = world.show("nope").unwrap_err().to_string();
    assert!(
        message.contains("nope") && message.contains("pkg-00"),
        "{message}"
    );
    assert!(
        message.contains("pkg-19") && !message.contains("pkg-20"),
        "{message}"
    );
    assert!(message.contains("and 5 more"), "{message}");
}

#[test]
fn nothing_installed_is_a_clear_error() {
    let world = World::new();
    let message = world.show("x").unwrap_err().to_string();
    assert!(message.contains("installed: none"), "{message}");
}
