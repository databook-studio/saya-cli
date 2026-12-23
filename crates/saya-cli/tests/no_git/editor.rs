//! A machine without git (its own home, folder and `PATH`) and a small editor
//! that drives `saya acp` on it.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, atomic::AtomicBool, mpsc};
use std::time::Duration;

use serde_json::{Value, json};

use super::harness::{MockServer, ScriptStep, spawn_script_server};

const CONFIG: &str = "[ai]\nallow_data_sharing = true\n\n[memory]\nmode = 'off'\n";

pub(super) struct Machine {
    root: PathBuf,
    pub(super) folder: PathBuf,
    provider: MockServer,
}

impl Machine {
    /// `PATH` holds `sh` alone, plus a git that fails when `fake_git` is set.
    pub(super) fn new(label: &str, fake_git: bool, dot_git: bool, script: Vec<ScriptStep>) -> Self {
        let root = std::env::temp_dir().join(format!("saya-no-git-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["home", "bin", "folder", "config/saya"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let root = root.canonicalize().unwrap();
        std::os::unix::fs::symlink("/bin/sh", root.join("bin/sh")).unwrap();
        if fake_git {
            let git = root.join("bin/git");
            std::fs::write(&git, "#!/bin/sh\necho no developer tools >&2\nexit 1\n").unwrap();
            std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let folder = root.join("folder");
        if dot_git {
            std::fs::create_dir(folder.join(".git")).unwrap();
            std::fs::write(folder.join(".git/config"), "kept").unwrap();
        }
        std::fs::write(root.join("config/saya/config.toml"), CONFIG).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let provider = spawn_script_server(listener, script, Arc::new(AtomicBool::new(false)));
        Self {
            root,
            folder,
            provider,
        }
    }

    pub(super) fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_saya"));
        command
            .args(args)
            .current_dir(&self.folder)
            .env_clear()
            .env("PATH", self.root.join("bin"))
            .env("HOME", self.root.join("home"))
            .env("TMPDIR", std::env::temp_dir())
            .env("SAYA_CONFIG_HOME", self.root.join("config"))
            .env("SAYA_SESSION_DIR", self.root.join("sessions"))
            .env("SAYA_STATE_DB", self.root.join("state/saya/state.sqlite3"))
            .env("SAYA_PROVIDER", "openai_compatible")
            .env("SAYA_MODEL", "mock-model")
            .env(
                "SAYA_PROVIDER_BASE_URL",
                format!("{}/v1", self.provider.address),
            )
            .env("SAYA_API_KEY", "mock-secret")
            .stdin(Stdio::null());
        command
    }

    pub(super) fn assert_git_never_prompted(&self) {
        assert!(!self.root.join("home/Library/Developer").exists());
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub(super) struct Editor {
    child: Child,
    stdin: ChildStdin,
    frames: mpsc::Receiver<Value>,
    next_id: u64,
    /// Every frame read since it was last cleared.
    pub(super) seen: String,
}

impl Editor {
    pub(super) fn start(machine: &Machine) -> Self {
        Self::spawn(machine.command(&["acp"]))
    }

    pub(super) fn spawn(mut command: Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("saya starts");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, frames) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let frame = serde_json::from_str(&line).expect("a frame");
                if sender.send(frame).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            frames,
            next_id: 0,
            seen: String::new(),
        }
    }

    fn send(&mut self, value: Value) {
        writeln!(self.stdin, "{value}").unwrap();
    }

    /// The answer to one request, allowing each permission asked on the way.
    pub(super) fn call(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let frame = self
                .frames
                .recv_timeout(Duration::from_secs(60))
                .unwrap_or_else(|_| panic!("no answer to {method}"));
            self.seen.push_str(&frame.to_string());
            if frame["method"] == "session/request_permission" {
                let reply = json!({"outcome": {"outcome": "selected", "optionId": "allow_once"}});
                self.send(json!({"jsonrpc": "2.0", "id": frame["id"], "result": reply}));
            } else if frame["id"] == id && frame.get("method").is_none() {
                return frame;
            }
        }
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
