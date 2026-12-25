//! A test's scratch directory is a temp directory. A path relative to the
//! working directory lands in the crate's own source tree (`cargo test` runs
//! with the package as cwd), where it leaves a `target/` folder behind.

use std::fs;
use std::path::Path;

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "target" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_test_roots_its_scratch_directory_at_a_cwd_relative_target() {
    // The needles are assembled so this file does not match itself.
    let needles = [
        ["Path::new(\"", "target\")"].concat(),
        ["PathBuf::from(\"", "target\")"].concat(),
        ["Path::new(\"", "target/"].concat(),
    ];
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
    rust_files(&root.join("tests"), &mut files);
    let mut offenders = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).expect("a source file reads");
        let lines: Vec<&str> = text.lines().collect();
        for (number, line) in lines.iter().enumerate() {
            let relative_join = line.contains(&[".join(\"", "target\")"].concat())
                && lines[number.saturating_sub(3)..=number]
                    .iter()
                    .any(|nearby| nearby.contains("current_dir()"));
            if relative_join || needles.iter().any(|needle| line.contains(needle.as_str())) {
                offenders.push(format!("{}:{}", file.display(), number + 1));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "use a temp directory, not a cwd-relative `target`: {offenders:#?}"
    );
}

/// The spawned binary resolves the user's folders like any other run, so a test
/// file that builds its command says where they are, itself or through the
/// `isolate`/`isolated` helpers. Without this a new test writes into the
/// developer's own state folder and still passes.
#[test]
fn every_test_that_spawns_the_binary_places_its_folders() {
    let spawns = [
        ["Command::new(env!(\"CARGO_BIN_", "EXE_saya\")"].concat(),
        ["saya_command::", "saya()"].concat(),
    ];
    let places = ["\"HOME\"", "SAYA_STATE_DB", "env_clear", "isolate"];
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&root.join("tests"), &mut files);
    let offenders: Vec<String> = files
        .iter()
        .filter(|file| {
            let text = fs::read_to_string(file).expect("a source file reads");
            !file.ends_with("support/saya_command.rs")
                && spawns.iter().any(|spawn| text.contains(spawn))
                && !places.iter().any(|needle| text.contains(needle))
        })
        .map(|file| file.display().to_string())
        .collect();
    assert!(
        offenders.is_empty(),
        "give the spawned binary a temporary HOME or SAYA_STATE_DB: {offenders:#?}"
    );
}
