//! The real binary on a pty, over a private checkout and the held provider.

use super::provider::Provider;
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

const SIZE: (u16, u16) = (30, 100);

pub(crate) struct Session {
    root: PathBuf,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    writer: Box<dyn Write + Send>,
    output: std::sync::mpsc::Receiver<Vec<u8>>,
    parser: vt100::Parser,
    provider: Provider,
}

impl Session {
    pub(crate) fn open(label: &str, hold: usize) -> Self {
        let root = std::env::temp_dir().join(format!("saya-steer-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        std::fs::create_dir_all(home.join("saya")).expect("config home");
        let repo = root.join("repo");
        std::fs::create_dir_all(&repo).expect("checkout");
        std::fs::write(repo.join("notes.txt"), "alpha\nbeta\n").expect("notes");
        for args in [
            ["init", "--quiet"].as_slice(),
            ["config", "user.name", "Steer Fixture"].as_slice(),
            ["config", "user.email", "steer@example.invalid"].as_slice(),
            ["commit", "--quiet", "--allow-empty", "-m", "baseline"].as_slice(),
        ] {
            let status = std::process::Command::new("git")
                .args(args)
                .current_dir(&repo)
                .status()
                .expect("git runs");
            assert!(status.success());
        }
        let provider = Provider::spawn(hold);
        std::fs::write(
            home.join("saya/config.toml"),
            format!(
                "[ai]\nprovider = 'openai_compatible'\nbase_url = '{}'\nmodel = 'pty-fixture'\n",
                provider.endpoint()
            ),
        )
        .expect("config");
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: SIZE.0,
                cols: SIZE.1,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("a pty");
        let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_saya"));
        command.args([
            "--workspace",
            repo.to_str().unwrap(),
            "--approval-mode",
            "ask",
        ]);
        command.cwd(&repo);
        command.env("HOME", &home);
        command.env("SAYA_CONFIG_HOME", &home);
        command.env("SAYA_STATE_DB", home.join("state.sqlite3"));
        command.env_remove("SAYA_API_KEY");
        command.env_remove("SAYA_AI_API_KEY");
        let child = pair
            .slave
            .spawn_command(command)
            .expect("the surface starts");
        drop(pair.slave);
        let writer = pair.master.take_writer().expect("writer");
        let mut reader = pair.master.try_clone_reader().expect("reader");
        let (tx, output) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut buffer = [0_u8; 4096];
            while let Ok(count) = reader.read(&mut buffer) {
                if count == 0 || tx.send(buffer[..count].to_vec()).is_err() {
                    break;
                }
            }
        });
        Self {
            root,
            child,
            writer,
            output,
            parser: vt100::Parser::new(SIZE.0, SIZE.1, 0),
            provider,
        }
    }

    pub(crate) fn provider(&self) -> &Provider {
        &self.provider
    }

    pub(crate) fn screen(&self) -> String {
        self.parser
            .screen()
            .rows(0, SIZE.1)
            .map(|row| row.trim_end().to_owned())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub(crate) fn send(&mut self, bytes: &[u8]) {
        self.writer.write_all(bytes).expect("bytes reach the pty");
        self.writer.flush().expect("flushed");
    }

    pub(crate) fn send_line(&mut self, line: &str) {
        self.send(line.as_bytes());
        self.send(b"\r");
    }

    pub(crate) fn wait_for(&mut self, needle: &str, within: Duration) {
        let started = Instant::now();
        while !self.screen().contains(needle) {
            assert!(
                started.elapsed() < within,
                "the screen never showed {needle:?}; screen:\n{}",
                self.screen()
            );
            if let Ok(bytes) = self.output.recv_timeout(Duration::from_millis(100)) {
                self.parser.process(&bytes);
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.try_wait();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
