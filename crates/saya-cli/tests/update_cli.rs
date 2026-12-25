//! `saya update` against a local fake release endpoint, driven through a copy
//! of the real binary in a scratch directory (the cargo-built binary and any
//! installed `saya` are never replaced). Nothing here reaches the network.
#![allow(dead_code)]

#[path = "support/saya_command.rs"]
mod saya_command;

#[path = "update_support/mod.rs"]
mod support;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use support::{archives::*, server::FakeRelease, temp_dir};

const OLD: &[u8] = b"OLD-BINARY";

/// A copy of the real binary standing in for an installed `saya`.
fn install_copy(dir: &Path, subdir: &str) -> PathBuf {
    let exe = dir
        .join(subdir)
        .join(format!("saya{}", std::env::consts::EXE_SUFFIX));
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_saya"), &exe).unwrap();
    exe
}

fn run_update(exe: &Path, home: &Path, base: &str, args: &[&str]) -> (Output, String) {
    let output = Command::new(exe)
        .arg("update")
        .args(args)
        .env("HOME", home)
        .env("SAYA_STATE_DB", home.join("state.sqlite3"))
        .env("SAYA_RELEASE_BASE_URL", base)
        .env_remove("XDG_DATA_HOME")
        .env_remove("APPDATA")
        .output()
        .expect("saya update runs");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output, text)
}

fn scene(label: &str) -> (tempfile::TempDir, PathBuf, Vec<u8>) {
    let dir = temp_dir(label);
    let exe = install_copy(dir.path(), "bin");
    let before = fs::read(&exe).unwrap();
    (dir, exe, before)
}

fn names(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

#[test]
fn a_newer_release_replaces_the_installed_binary() {
    let (dir, exe, _) = scene("cli-newer");
    let server = FakeRelease::start(release_files("99.0.0", b"NEW-BINARY", false));
    let (output, text) = run_update(&exe, dir.path(), &server.url(), &[]);
    assert!(output.status.success(), "{text}");
    assert!(
        text.contains("99.0.0") && text.contains("checksum verified"),
        "{text}"
    );
    assert_eq!(fs::read(&exe).unwrap(), b"NEW-BINARY");
}

#[test]
fn the_same_or_an_older_release_leaves_the_binary_alone() {
    for (label, version) in [
        ("cli-same", env!("CARGO_PKG_VERSION")),
        ("cli-older", "0.0.1"),
    ] {
        let (dir, exe, before) = scene(label);
        let server = FakeRelease::start(release_files(version, b"NEW-BINARY", false));
        let (output, text) = run_update(&exe, dir.path(), &server.url(), &[]);
        assert!(output.status.success(), "{text}");
        assert!(text.contains("up to date"), "{text}");
        assert_eq!(fs::read(&exe).unwrap(), before);
    }
}

#[test]
fn a_bad_checksum_refuses_and_leaves_the_binary_untouched() {
    let (dir, exe, before) = scene("cli-badsum");
    let server = FakeRelease::start(release_files("99.0.0", b"NEW-BINARY", true));
    let (output, text) = run_update(&exe, dir.path(), &server.url(), &[]);
    assert!(!output.status.success(), "{text}");
    assert!(text.contains("checksum mismatch"), "{text}");
    assert_eq!(fs::read(&exe).unwrap(), before);
    assert_eq!(
        names(exe.parent().unwrap()).len(),
        1,
        "no temp files beside the binary"
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_binary_in_the_archive_is_refused() {
    let (dir, exe, before) = scene("cli-symlink");
    let stage = format!("saya-99.0.0-{}", host_triple());
    let archive = tar_gz(&[Entry::Symlink(&format!("{stage}/saya"), "/bin/sh")]);
    let server = FakeRelease::start(with_archive(&format!("{stage}.tar.gz"), archive, false));
    let (output, text) = run_update(&exe, dir.path(), &server.url(), &[]);
    assert!(!output.status.success(), "{text}");
    assert!(text.contains("not a regular file"), "{text}");
    assert_eq!(fs::read(&exe).unwrap(), before);
}

#[test]
fn a_homebrew_install_prints_the_brew_command_and_makes_no_request() {
    let dir = temp_dir("cli-brew");
    let exe = install_copy(dir.path(), "Cellar/saya/0.0.1/bin");
    let before = fs::read(&exe).unwrap();
    let server = FakeRelease::start(release_files("99.0.0", b"NEW-BINARY", false));
    let (output, text) = run_update(&exe, dir.path(), &server.url(), &[]);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("brew upgrade saya"), "{text}");
    assert_eq!(fs::read(&exe).unwrap(), before);
    assert!(server.hits().is_empty(), "{:?}", server.hits());
}

#[test]
fn check_reports_a_newer_release_without_changing_anything() {
    let (dir, exe, before) = scene("cli-check");
    let server = FakeRelease::start(release_files("99.0.0", b"NEW-BINARY", false));
    let (output, text) = run_update(&exe, dir.path(), &server.url(), &["--check"]);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("99.0.0 is available"), "{text}");
    assert_eq!(fs::read(&exe).unwrap(), before);
    assert_eq!(server.hits(), vec!["/SHA256SUMS".to_owned()]);
}

#[test]
fn a_release_base_that_is_not_https_is_refused() {
    let (dir, exe, before) = scene("cli-http");
    let (output, text) = run_update(&exe, dir.path(), "http://example.com/releases", &[]);
    assert!(!output.status.success(), "{text}");
    assert!(text.contains("https"), "{text}");
    assert_eq!(fs::read(&exe).unwrap(), before);
}

/// Headless launches (`-p`, and a piped line session) make no release request
/// and print no update line, even with the endpoint reachable.
#[test]
fn headless_launches_make_no_release_request() {
    use std::io::Write;
    let dir = temp_dir("cli-headless");
    let home = dir.path();
    let workspace = home.join("ws");
    fs::create_dir_all(&workspace).unwrap();
    fs::write(home.join("demo.sqlite3"), b"").unwrap();
    let config = "[ai]\nprovider = 'ollama'\nmodel = 'smoke'\n\n[run]\nmax_rows = 10\n";
    fs::write(home.join("config.toml"), config).unwrap();
    let profile = format!(
        "[profiles.demo]\ntype = 'sqlite'\npath = '{}'\nread_only = false\n",
        home.join("demo.sqlite3").display()
    );
    fs::write(home.join("connections.toml"), profile).unwrap();
    let server = FakeRelease::start(release_files("99.0.0", b"NEW-BINARY", false));
    let launch = |extra: &[&str], stdin: &str| {
        let mut child = crate::saya_command::saya()
            .args(["--config", home.join("config.toml").to_str().unwrap()])
            .args([
                "--connections",
                home.join("connections.toml").to_str().unwrap(),
            ])
            .args(["--approval-mode", "read-only"])
            .args(extra)
            .current_dir(&workspace)
            .env("HOME", home)
            .env("SAYA_STATE_DB", home.join("state.sqlite3"))
            .env("SAYA_SESSION_DIR", home.join("sessions"))
            .env("SAYA_RELEASE_BASE_URL", server.url())
            .env_remove("SAYA_NO_UPDATE_CHECK")
            .env_remove("SAYA_PROVIDER")
            .env_remove("OPENROUTER_API_KEY")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("saya spawns");
        // Stay open long enough that a background check, had the launch
        // started one, would have reached the endpoint by now.
        if !stdin.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(1500));
        }
        let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
        let output = child.wait_with_output().unwrap();
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    };
    let printed = [
        launch(&["-p", "hello"], ""),
        launch(&["--workspace", workspace.to_str().unwrap()], "/exit\n"),
    ];
    // The launches really ran: `-p` got past argument checks and the session
    // reached its own exit.
    assert!(!printed[0].contains("not a one-shot"), "{}", printed[0]);
    assert!(!printed[1].contains("Error:"), "{}", printed[1]);
    assert!(server.hits().is_empty(), "{:?}", server.hits());
    assert!(
        printed.iter().all(|text| !text.contains("99.0.0")),
        "{printed:?}"
    );
}
