//! The start-up new-version line, from a real `saya` on a pty: shown once and
//! before the interface takes the screen, checked at most once a day, and off
//! by the environment variable or the config key. A local fake release
//! endpoint stands in for GitHub.
#![cfg(not(windows))]
#![allow(dead_code)]

#[path = "support/provider_env.rs"]
mod provider_env;
#[path = "update_support/mod.rs"]
mod support;

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::{
    io::{Read, Write},
    path::Path,
    time::{Duration, Instant},
};
use support::{archives::release_files, server::FakeRelease, temp_dir};

const ALT_ENTER: &[u8] = b"\x1b[?1049h";
const DEADLINE: Duration = Duration::from_secs(60);

fn scratch(label: &str, ui_table: &str) -> tempfile::TempDir {
    let dir = temp_dir(label);
    let home = dir.path();
    std::fs::create_dir_all(home.join("launch-dir")).unwrap();
    std::fs::write(home.join("demo.sqlite3"), b"").unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!("[ai]\nmodel = 'smoke'\n\n[run]\nmax_rows = 10\n\n{ui_table}"),
    )
    .unwrap();
    std::fs::write(
        home.join("connections.toml"),
        format!(
            "[profiles.demo]\ntype = 'sqlite'\npath = '{}'\nread_only = false\n",
            home.join("demo.sqlite3").display()
        ),
    )
    .unwrap();
    dir
}

/// Launch the TUI, quit through its own command, and return every raw byte.
fn launch(home: &Path, base: &str, env: &[(&str, &str)]) -> (Vec<u8>, String) {
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("pty");
    let launch_dir = home.join("launch-dir");
    let mut cmd = CommandBuilder::new(env!("CARGO_BIN_EXE_saya"));
    cmd.env("HOME", home);
    cmd.env("SAYA_CONFIG_HOME", home.join("config-home"));
    cmd.env("SAYA_SESSION_DIR", home.join("sessions"));
    cmd.env("SAYA_STATE_DB", home.join("state.sqlite3"));
    cmd.env("SAYA_RELEASE_BASE_URL", base);
    for name in provider_env::PROVIDER_ENV {
        cmd.env_remove(name);
    }
    for name in [
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "APPDATA",
        "SAYA_API_KEY",
        "SAYA_NO_UPDATE_CHECK",
    ] {
        cmd.env_remove(name);
    }
    for (name, value) in env {
        cmd.env(name, value);
    }
    cmd.cwd(&launch_dir);
    cmd.args([
        "--config",
        home.join("config.toml").to_str().unwrap(),
        "--connections",
        home.join("connections.toml").to_str().unwrap(),
        "--approval-mode",
        "read-only",
        "--workspace",
        launch_dir.to_str().unwrap(),
    ]);
    let mut child = pair.slave.spawn_command(cmd).expect("spawn saya");
    drop(pair.slave);
    let mut writer = pair.master.take_writer().expect("writer");
    let mut reader = pair.master.try_clone_reader().expect("reader");
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let (mut raw, mut parser) = (Vec::new(), vt100::Parser::new(24, 80, 0));
    let start = Instant::now();
    let mut quit_sent = false;
    let mut ready_screen = String::new();
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(bytes) => {
                parser.process(&bytes);
                raw.extend_from_slice(&bytes);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
        if !quit_sent && parser.screen().contents().contains("? help") {
            // Let the first frames land, then read what the interface shows.
            std::thread::sleep(Duration::from_millis(700));
            while let Ok(bytes) = rx.try_recv() {
                parser.process(&bytes);
                raw.extend_from_slice(&bytes);
            }
            ready_screen = parser.screen().contents();
            writer.write_all(b"/quit\r").unwrap();
            writer.flush().unwrap();
            quit_sent = true;
        }
        if start.elapsed() > DEADLINE {
            let _ = child.kill();
            panic!(
                "saya did not finish; screen:\n{}",
                parser.screen().contents()
            );
        }
    }
    let _ = child.wait();
    (raw, ready_screen)
}

fn line_before_screen(raw: &[u8], needle: &str) -> bool {
    let cut = raw
        .windows(ALT_ENTER.len())
        .position(|w| w == ALT_ENTER)
        .unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..cut]).contains(needle)
}

fn wait_for_cache(home: &Path) {
    let file = home.join("update-check.json");
    let start = Instant::now();
    while !file.exists() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the background check never wrote its cache"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_line_appears_in_the_interface_on_the_start_after_the_check_and_only_once() {
    let dir = scratch("pty-line", "");
    let home = dir.path();
    let server = FakeRelease::start(release_files("99.0.0", b"BIN", false));

    let (first, first_screen) = launch(home, &server.url(), &[]);
    wait_for_cache(home);
    assert!(
        !first_screen.contains("99.0.0"),
        "the first start never waits for the network"
    );

    let (second, second_screen) = launch(home, &server.url(), &[]);
    assert!(
        second_screen.contains("99.0.0 is available"),
        "{second_screen}"
    );
    assert!(
        !line_before_screen(&second, "99.0.0"),
        "not printed ahead of the interface"
    );

    let (_, third_screen) = launch(home, &server.url(), &[]);
    assert!(!third_screen.contains("99.0.0"), "shown once");
    assert!(!String::from_utf8_lossy(&first).contains("99.0.0"));
    assert_eq!(
        server.hits(),
        vec!["/SHA256SUMS".to_owned()],
        "one request across three starts"
    );
}

#[test]
fn the_environment_variable_turns_the_check_off() {
    let dir = scratch("pty-env", "");
    let server = FakeRelease::start(release_files("99.0.0", b"BIN", false));
    launch(dir.path(), &server.url(), &[("SAYA_NO_UPDATE_CHECK", "1")]);
    assert!(server.hits().is_empty(), "{:?}", server.hits());
    assert!(!dir.path().join("update-check.json").exists());
}

#[test]
fn the_config_key_turns_the_check_off() {
    let dir = scratch("pty-config", "[ui]\nupdate_check = false\n");
    let server = FakeRelease::start(release_files("99.0.0", b"BIN", false));
    launch(dir.path(), &server.url(), &[]);
    assert!(server.hits().is_empty(), "{:?}", server.hits());
}
