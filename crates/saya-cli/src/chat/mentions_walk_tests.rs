//! The walk behind the `@` list: the file tools' own listing, under bounds, and
//! never a path the read tool refuses.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use saya_harness::workspace::Workspace;

use super::{Bounds, candidates, keep_listable, walk};

/// A workspace under the system temp directory, removed when it drops.
struct Fixture {
    root: PathBuf,
    ws: Workspace,
    _dir: tempfile::TempDir,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let dir = tempfile::Builder::new()
            .prefix(&format!("saya-mentions-{label}-"))
            .tempdir()
            .expect("fixture directory must create");
        let root = dir.path().to_path_buf();
        let ws = Workspace::open(&root).expect("workspace root must open");
        Self {
            root,
            ws,
            _dir: dir,
        }
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        let at = self.root.join(path);
        fs::create_dir_all(at.parent().expect("a parent")).expect("parent must create");
        fs::write(at, bytes).expect("fixture file must write");
    }
}

/// The privacy rule, stated on the list itself: a path the read tool refuses is
/// never listed, whatever walk produced it.
#[test]
fn a_private_path_is_never_listed() {
    let paths = [
        "src/main.rs",
        ".env",
        ".env.local",
        "id_rsa",
        "deploy/server.pem",
        ".ssh/config",
        ".aws/credentials",
        "README.md",
    ]
    .map(str::to_owned)
    .to_vec();
    let kept = keep_listable(paths);
    assert_eq!(kept, vec!["src/main.rs", "README.md"], "{kept:?}");
}

/// The walk's listing, end to end: ignored and private files are not offered.
#[test]
fn the_listing_offers_no_ignored_or_private_path() {
    let fixture = Fixture::new("listing");
    fixture.write(".gitignore", b"target/\n");
    fixture.write("src/main.rs", b"fn main() {}\n");
    fixture.write("target/generated.rs", b"fn generated() {}\n");
    fixture.write(".env", b"TOKEN=placeholder\n");
    fixture.write("id_rsa", b"placeholder key material\n");
    fixture.write(".ssh/known", b"placeholder\n");
    let listing = candidates(&fixture.ws, "");
    assert!(listing.paths.contains(&"src/main.rs".to_owned()));
    for path in ["target/generated.rs", ".env", "id_rsa", ".ssh/known"] {
        assert!(
            !listing.paths.contains(&path.to_owned()),
            "{path} is never offered: {:?}",
            listing.paths
        );
    }
    assert!(!listing.more, "a small tree is listed whole");
}

/// The walk visits at most its entry bound, and says it stopped.
#[test]
fn the_walk_stops_at_its_entry_bound_and_says_so() {
    let fixture = Fixture::new("entries");
    for n in 0..20 {
        fixture.write(&format!("d/f{n:02}.txt"), b"x");
    }
    let bounds = Bounds {
        entries: 5,
        ..Bounds::default()
    };
    let listing = walk(&fixture.ws, "", bounds);
    assert!(listing.more, "the bound ended the walk: {listing:?}");
    assert!(listing.paths.len() <= 5, "{:?}", listing.paths);
}

/// The walk holds at most its path bound, and says the rest were left out.
#[test]
fn the_walk_holds_at_most_its_path_bound() {
    let fixture = Fixture::new("held");
    for n in 0..12 {
        fixture.write(&format!("f{n:02}.txt"), b"x");
    }
    let bounds = Bounds {
        held: 4,
        ..Bounds::default()
    };
    let listing = walk(&fixture.ws, "", bounds);
    assert_eq!(listing.paths.len(), 4, "{:?}", listing.paths);
    assert!(listing.more);
}

/// A walk past its time budget keeps what it reached and says there is more.
#[test]
fn a_walk_past_its_budget_says_there_is_more() {
    let fixture = Fixture::new("budget");
    for n in 0..10 {
        fixture.write(&format!("f{n}.txt"), b"x");
    }
    let bounds = Bounds {
        budget: Duration::ZERO,
        ..Bounds::default()
    };
    assert!(walk(&fixture.ws, "", bounds).more);
}

/// A narrowed walk finds a file the full list's bound left out.
#[test]
fn a_narrowed_walk_finds_what_the_bound_left_out() {
    let fixture = Fixture::new("narrow");
    for n in 0..12 {
        fixture.write(&format!("a{n:02}.txt"), b"x");
    }
    fixture.write("zz/target_file.rs", b"x");
    let bounds = Bounds {
        held: 4,
        ..Bounds::default()
    };
    let narrowed = walk(&fixture.ws, "target_file", bounds);
    assert_eq!(narrowed.paths, vec!["zz/target_file.rs"]);
    assert!(!narrowed.more);
}
