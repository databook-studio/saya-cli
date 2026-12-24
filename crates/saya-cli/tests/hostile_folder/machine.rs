//! An isolated home and folder with the real git, and an editor over `saya acp`
//! that refuses every permission it is asked for and records the asks.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, atomic::AtomicBool, mpsc};
use std::time::Duration;

use serde_json::{Value, json};

use super::harness::{MockServer, ScriptStep, spawn_script_server};

const CONFIG: &str = "[ai]\nallow_data_sharing = true\n\n[memory]\nmode = 'off'\n";

pub struct Machine {
    pub root: PathBuf,
    pub folder: PathBuf,
    provider: MockServer,
}

impl Machine {
    pub fn new(label: &str, script: Vec<ScriptStep>) -> Self {
        let root =
            std::env::temp_dir().join(format!("saya-hostile-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["home", "folder", "config/saya", "outside"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let root = root.canonicalize().unwrap();
        std::fs::write(root.join("config/saya/config.toml"), CONFIG).unwrap();
        std::fs::write(
            root.join("home/.gitconfig"),
            "[user]\n\tname = T\n\temail = t@example.invalid\n[init]\n\tdefaultBranch = main\n",
        )
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let provider = spawn_script_server(listener, script, Arc::new(AtomicBool::new(false)));
        Self {
            folder: root.join("folder"),
            root,
            provider,
        }
    }

    /// Git in `dir`, with this machine's home.
    pub fn git(&self, dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("HOME", self.root.join("home"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("git runs");
        assert!(status.success(), "git {args:?}");
    }

    /// The commit `dir` is at.
    pub fn head(&self, dir: &Path) -> String {
        let out = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(dir)
            .env("HOME", self.root.join("home"))
            .output()
            .expect("git runs");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// A repository with one commit and one changed file.
    pub fn repository(&self, dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        self.git(dir, &["init", "-q"]);
        std::fs::write(dir.join("kept.txt"), "one\n").unwrap();
        self.git(dir, &["add", "kept.txt"]);
        self.git(dir, &["commit", "-qm", "first"]);
        std::fs::write(dir.join("kept.txt"), "one\ntwo\n").unwrap();
    }

    /// A script that leaves `marker` behind when anything runs it.
    pub fn program(&self) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let marker = self.root.join("outside/ran");
        let program = self.root.join("outside/program.sh");
        std::fs::write(
            &program,
            format!("#!/bin/sh\necho ran >> '{}'\ncat\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        (program, marker)
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_saya"));
        command
            .args(args)
            .current_dir(&self.folder)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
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

    /// Every request body the provider received.
    pub fn bodies(&self) -> String {
        self.provider.bodies.lock().unwrap().join("\n")
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub struct Editor {
    child: Child,
    stdin: ChildStdin,
    frames: mpsc::Receiver<Value>,
    next_id: u64,
    /// The permission requests received, in order.
    pub asked: Vec<Value>,
    /// Every `session/update` received, in order.
    pub updates: Vec<Value>,
}

impl Editor {
    /// A process with one open session on the machine's folder.
    pub fn open(machine: &Machine) -> (Self, String) {
        Self::open_without(machine, &[])
    }

    /// The same, with these variables taken out of the process environment.
    pub fn open_without(machine: &Machine, unset: &[&str]) -> (Self, String) {
        let mut command = machine.command(&["acp"]);
        for name in unset {
            command.env_remove(name);
        }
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
                if sender
                    .send(serde_json::from_str(&line).expect("a frame"))
                    .is_err()
                {
                    break;
                }
            }
        });
        let mut editor = Self {
            child,
            stdin,
            frames,
            next_id: 0,
            asked: Vec::new(),
            updates: Vec::new(),
        };
        editor.call("initialize", json!({"protocolVersion": 1}));
        let opened = editor.call(
            "session/new",
            json!({"cwd": machine.folder, "mcpServers": []}),
        );
        let session = opened["result"]["sessionId"]
            .as_str()
            .unwrap_or_else(|| panic!("{opened}"))
            .to_owned();
        (editor, session)
    }

    fn send(&mut self, value: Value) {
        writeln!(self.stdin, "{value}").unwrap();
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let frame = self
                .frames
                .recv_timeout(Duration::from_secs(60))
                .unwrap_or_else(|_| panic!("no answer to {method}"));
            if frame["method"] == "session/request_permission" {
                let reply = json!({"outcome": {"outcome": "selected", "optionId": "reject_once"}});
                self.send(json!({"jsonrpc": "2.0", "id": frame["id"], "result": reply}));
                self.asked.push(frame);
            } else if frame["method"] == "session/update" {
                self.updates.push(frame);
            } else if frame["id"] == id && frame.get("method").is_none() {
                return frame;
            }
        }
    }

    pub fn prompt(&mut self, session: &str) {
        let answer = self.call(
            "session/prompt",
            json!({"sessionId": session, "prompt": [{"type": "text", "text": "look around"}]}),
        );
        assert_eq!(answer["result"]["stopReason"], "end_turn", "{answer}");
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
