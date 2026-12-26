//! What quitting an editor or the app does: the connection ends while the
//! binary has MCP servers starting, running, or a chat still opening. Nothing it
//! started may be left, and soon: a host ends the binary itself when it takes
//! long.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::json;

use super::{CONFIG, Editor, server, stderr};
use crate::harness::spawn_child_with_config_extra;

/// How long a slow server is waited for before the chat opens, the longest a
/// person can set: far longer than [`SOON`], so an end that waits is seen.
const PATIENCE_MS: u64 = 30_000;
const SOON: Duration = Duration::from_secs(15);

/// A folder for the servers' programs and what they leave behind.
struct Programs(PathBuf);

impl Drop for Programs {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Programs {
    fn new(label: &str) -> Self {
        let name = format!("saya-acp-servers-{label}-{}", std::process::id());
        let root = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        // Not on Windows: a `.cmd` cannot run from the long form this gives.
        #[cfg(unix)]
        let root = root.canonicalize().unwrap();
        Self(root)
    }

    fn entry(&self, name: &str, answers: bool) -> String {
        let command = platform::program(&self.0, name, answers);
        format!(
            "\n[mcp_servers.{name}]\ncommand = '{}'\nstartup_timeout_ms = {PATIENCE_MS}\n",
            command.display()
        )
    }

    fn until(&self, name: &str, running: bool, what: &str) {
        let until = Instant::now() + SOON;
        while platform::runs(&self.0, name) != running {
            assert!(Instant::now() < until, "{name}: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(unix)]
mod platform {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A server with a child of its own; both pids are written down.
    pub(super) fn program(root: &Path, name: &str, answers: bool) -> PathBuf {
        let talk = if answers {
            r#"read line
echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{}}}'
read line
read line
echo '{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}'
"#
        } else {
            ""
        };
        let pids = root.join(name).display().to_string();
        let path = root.join(format!("{name}.sh"));
        let text = format!(
            "#!/bin/sh\nsleep 300 >/dev/null 2>&1 &\necho \"$$ $!\" > '{pids}'\n{talk}sleep 300\n"
        );
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    pub(super) fn runs(root: &Path, name: &str) -> bool {
        let pids = std::fs::read_to_string(root.join(name)).unwrap_or_default();
        let pids: Vec<i32> = pids.split(' ').flat_map(|p| p.trim().parse()).collect();
        pids.into_iter().any(alive)
    }

    /// A dead process nobody has reaped yet does not count.
    fn alive(pid: i32) -> bool {
        // SAFETY: signal 0 only asks whether the process exists.
        if unsafe { libc::kill(pid, 0) } != 0 {
            return false;
        }
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        let state = stat.rsplit(')').next().unwrap_or_default().trim_start();
        !state.starts_with('Z')
    }
}

#[cfg(windows)]
mod platform {
    use super::*;

    /// A `.cmd` that runs a copy of the fixture server, as `npx.cmd` runs node.
    pub(super) fn program(root: &Path, name: &str, answers: bool) -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let fixture = exe
            .ancestors()
            .map(|folder| folder.join("examples").join("mcp_fixture_server.exe"))
            .find(|file| file.is_file())
            .expect("the MCP fixture server example is built");
        std::fs::copy(fixture, root.join(format!("{name}.exe"))).unwrap();
        // The delay outlives a closed input, so the server cannot end itself.
        let delay = if answers { 0 } else { 600_000 };
        let path = root.join(format!("{name}.cmd"));
        let text = format!("@set FIXTURE_DELAY_MS={delay}\r\n@\"%~dp0{name}.exe\"\r\n");
        std::fs::write(&path, text).unwrap();
        path
    }

    /// Windows does not let a running program's file be opened for writing.
    pub(super) fn runs(root: &Path, name: &str) -> bool {
        let file = root.join(format!("{name}.exe"));
        std::fs::OpenOptions::new().write(true).open(file).is_err()
    }
}

/// Ends the connection as soon as `ready` says so and requires a clean, prompt
/// exit that leaves none of `names` running.
fn quits(label: &str, servers: &[(&str, bool)], opened: bool) {
    let programs = Programs::new(label);
    let mut config = CONFIG.to_owned();
    for (name, answers) in servers {
        config.push_str(&programs.entry(name, *answers));
    }
    let provider = server(vec![]);
    let mut child = spawn_child_with_config_extra(&provider.address, &config, label, &["acp"]);
    let cwd = child.config_root().join("cwd");
    {
        let mut editor = Editor::new(&mut child);
        editor.call("initialize", json!({"protocolVersion": 1}));
        let opening = editor.start("session/new", json!({"cwd": cwd, "mcpServers": []}));
        if opened {
            let answer = editor.answer(opening, "allow_once");
            assert!(answer["result"]["sessionId"].is_string(), "{answer}");
        }
    }
    for (name, _) in servers {
        programs.until(name, true, "never started");
    }
    let ended = Instant::now();
    child.close_stdin();
    let process = child.guard.0.as_mut().unwrap();
    let status = loop {
        if let Some(status) = process.try_wait().unwrap() {
            break status;
        }
        assert!(ended.elapsed() < SOON, "the end waited for a server");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(status.success(), "stderr: {}", stderr(&child));
    for (name, _) in servers {
        programs.until(name, false, "left running");
    }
}

#[test]
fn the_end_of_the_connection_leaves_no_running_server() {
    quits("acp-quit-running", &[("ready", true)], true);
}

#[test]
fn the_end_of_the_connection_leaves_nothing_of_a_chat_that_is_opening() {
    quits(
        "acp-quit-opening",
        &[("ready", true), ("slow", false)],
        false,
    );
}
