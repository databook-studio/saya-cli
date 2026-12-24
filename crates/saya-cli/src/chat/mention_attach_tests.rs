//! What a message carries: the files its mentions name, bounded per file and in
//! total, refused where the file tools refuse them.

use std::fs;
use std::path::PathBuf;

use saya_harness::workspace::Workspace;

use super::{HEADER, MAX_FILE_BYTES, MAX_TOTAL_BYTES, attach, private_sentence};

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
        fs::create_dir_all(root.join("src")).expect("fixture directory must create");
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

/// A mentioned file rides the message: the model reads it without a tool call.
#[test]
fn a_mentioned_file_rides_the_message() {
    let fixture = Fixture::new("rides");
    fixture.write("src/main.rs", b"fn main() {}\n");
    let carried = attach("what does @src/main.rs do?", Some(&fixture.ws));
    assert!(
        carried.starts_with("what does @src/main.rs do?"),
        "{carried}"
    );
    assert!(carried.contains(HEADER), "{carried}");
    assert!(
        carried.contains("--- src/main.rs (13 bytes) ---"),
        "{carried}"
    );
    assert!(carried.contains("fn main() {}"), "{carried}");
}

/// A message that mentions nothing is the words that were typed: the request's
/// budget is exactly what it was before mentions existed.
#[test]
fn a_message_without_mentions_carries_nothing() {
    let fixture = Fixture::new("plain");
    fixture.write("src/main.rs", b"fn main() {}\n");
    let message = "explain the composer";
    assert_eq!(attach(message, Some(&fixture.ws)), message);
    // And a run with no workspace carries nothing either, whatever was typed.
    assert_eq!(attach(message, None), message);
}

/// A file over the per-file bound is named with its size, never truncated into
/// the message: the model narrows with a ranged read instead of trusting half
/// a file.
#[test]
fn an_over_bound_file_is_named_with_its_size() {
    let fixture = Fixture::new("over");
    let size = MAX_FILE_BYTES as usize + 1;
    fixture.write("src/big.rs", &vec![b'x'; size]);
    let carried = attach("look at @src/big.rs", Some(&fixture.ws));
    assert!(
        carried.contains(&format!(
            "{size} bytes is over the {MAX_FILE_BYTES}-byte mention bound"
        )),
        "{carried}"
    );
    assert!(
        !carried.contains("xxxx"),
        "an over-bound file's bytes are not carried: {carried}"
    );
}

/// The total bound is spent once across every file: what does not fit is named
/// with the reason, so the model knows what it was not given.
#[test]
fn the_total_bound_is_spent_once_across_the_files() {
    let fixture = Fixture::new("total");
    let each = MAX_FILE_BYTES as usize;
    for index in 0..(MAX_TOTAL_BYTES / each + 1) {
        fixture.write(&format!("src/p{index}.rs"), &vec![b'x'; each]);
    }
    let message: String = (0..(MAX_TOTAL_BYTES / each + 1))
        .map(|index| format!("@src/p{index}.rs "))
        .collect();
    let carried = attach(&message, Some(&fixture.ws));
    assert!(
        carried.contains(&format!(
            "not attached: the {MAX_TOTAL_BYTES}-byte mention total is spent"
        )),
        "{carried}"
    );
}

/// A private path is refused with the read tool's own sentence — the same
/// string a `read` of that path answers with.
#[test]
fn a_private_path_is_refused_with_the_read_tools_sentence() {
    let fixture = Fixture::new("private");
    fixture.write(".env", b"TOKEN=placeholder\n");
    fixture.write("id_rsa", b"placeholder key material\n");
    let carried = attach("read @.env and @id_rsa", Some(&fixture.ws));
    for path in [".env", "id_rsa"] {
        let sentence = private_sentence(path);
        assert!(
            carried.contains(&sentence),
            "the read tool's own refusal for {path} is in the message: {carried}"
        );
        assert!(
            !carried.contains("TOKEN=placeholder") && !carried.contains("placeholder key"),
            "a private file's bytes never reach the message: {carried}"
        );
    }
    // The sentence is the read tool's: its own error text, unaltered.
    assert_eq!(
        private_sentence(".env"),
        saya_agent::ToolError::WorkspacePrivatePath {
            path: ".env".into()
        }
        .to_string()
    );
}

/// A mention goes through the read tool's door, so a link out of the folder or
/// onto a private file carries nothing.
#[cfg(unix)]
#[test]
fn a_mentioned_link_carries_nothing() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new("links");
    let outside = tempfile::tempdir().expect("outside must create");
    fs::write(outside.path().join("kept"), "OUTSIDE-BYTES\n").expect("outside file");
    fixture.write(".env", b"OUTSIDE-BYTES\n");
    symlink(outside.path().join("kept"), fixture.root.join("out.txt")).expect("link");
    symlink(outside.path(), fixture.root.join("away")).expect("link");
    symlink(".env", fixture.root.join("notes.txt")).expect("link");
    let carried = attach("@out.txt @away/kept @notes.txt", Some(&fixture.ws));
    assert!(!carried.contains("OUTSIDE-BYTES"), "{carried}");
}
