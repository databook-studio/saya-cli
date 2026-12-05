//! On a host the managed Node runtime does not support, the operator command
//! refuses with the platform named and creates no state. Only Linux x86-64
//! and Windows CI run this test.
#![cfg(not(all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

use std::{env, process::Command};

#[test]
fn install_node_refuses_by_naming_the_platform_and_creates_no_state() {
    let root = super::temp_root();
    let before = super::tree_paths(&root.0);
    let state_db = root.0.join("state.sqlite3");
    let output = Command::new(env!("CARGO_BIN_EXE_saya"))
        .args(["--non-interactive", "runtime", "install-node", "--yes"])
        .current_dir(root.0.join("launch"))
        .env_clear()
        .env("HOME", root.0.join("home"))
        .env("USERPROFILE", root.0.join("home"))
        .env("SAYA_CONFIG_HOME", root.0.join("config-home"))
        .env("SAYA_STATE_DB", &state_db)
        .env("PATH", "")
        .output()
        .unwrap();
    let message = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(5), "{message}");
    assert!(message.contains(env::consts::OS), "{message}");
    assert!(message.contains(env::consts::ARCH), "{message}");
    assert!(message.contains("arm64 macOS and arm64 Linux"), "{message}");
    assert!(!state_db.exists(), "{message}");
    assert_eq!(super::tree_paths(&root.0), before, "no state is created");
}

#[test]
fn check_node_refuses_by_naming_the_platform_and_creates_no_registry() {
    let root = super::temp_root();
    let project = root.0.join("project");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(
        project.join("package.json"),
        r#"{"name":"unsupported-host","version":"1.0.0"}"#,
    )
    .unwrap();
    std::fs::write(
        project.join("package-lock.json"),
        r#"{"name":"unsupported-host","version":"1.0.0","lockfileVersion":3,"requires":true,"packages":{"":{"name":"unsupported-host","version":"1.0.0"}}}"#,
    )
    .unwrap();
    let before = super::tree_paths(&root.0);
    let output = Command::new(env!("CARGO_BIN_EXE_saya"))
        .args([
            "--non-interactive",
            "runtime",
            "check-node",
            "--yes",
            "--action",
            "test-ci",
        ])
        .arg("--project")
        .arg(&project)
        .current_dir(root.0.join("launch"))
        .env_clear()
        .env("HOME", root.0.join("home"))
        .env("USERPROFILE", root.0.join("home"))
        .env("SAYA_CONFIG_HOME", root.0.join("config-home"))
        .env("SAYA_STATE_DB", root.0.join("state.sqlite3"))
        .env("PATH", "")
        .output()
        .unwrap();
    let message = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(5), "{message}");
    assert!(message.contains(env::consts::OS), "{message}");
    assert!(message.contains(env::consts::ARCH), "{message}");
    assert!(message.contains("arm64 macOS and arm64 Linux"), "{message}");
    assert_eq!(super::tree_paths(&root.0), before, "no registry is created");
}
