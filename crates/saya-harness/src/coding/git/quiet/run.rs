//! One bounded `git` call for the answer: no input, a capped capture, and the
//! tree killed at the deadline.

use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// An index of a hundred thousand files is under a tenth of this.
const MAX_BYTES: u64 = 64 * 1024 * 1024;

pub(super) struct Probe<'a> {
    pub(super) git: &'a Path,
    pub(super) env: &'a [(OsString, OsString)],
    pub(super) deadline: Instant,
}

impl Probe<'_> {
    /// The command's output, or `None` when it failed, overran, or was late.
    pub(super) fn run(&self, dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
        let mut command = Command::new(self.git);
        command
            .arg("--no-pager")
            .args(args)
            .current_dir(dir)
            .env_clear()
            .envs(self.env.iter().map(|(name, value)| (name, value)))
            .env("GIT_OPTIONAL_LOCKS", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command.spawn().ok()?;
        crate::proc::contain(&child);
        let pipe = child.stdout.take()?;
        let (sender, output) = mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let read = pipe.take(MAX_BYTES + 1).read_to_end(&mut bytes);
            let _ = sender.send(read.ok().map(|_| bytes));
        });
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if Instant::now() < self.deadline => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                _ => break None,
            }
        };
        let Some(status) = status else {
            let _ = crate::proc::kill_process_group(child.id());
            let _ = child.wait();
            return None;
        };
        let left = self.deadline.saturating_duration_since(Instant::now());
        let bytes = output.recv_timeout(left).ok()??;
        (status.success() && bytes.len() as u64 <= MAX_BYTES).then_some(bytes)
    }
}
