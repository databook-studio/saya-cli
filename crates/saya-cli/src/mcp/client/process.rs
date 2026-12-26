//! One stdio MCP server process, and the bounded exchange this client holds
//! with it.
//!
//! The transport is deliberately blocking and thread-owned rather than a tokio
//! child: a server has to be started from a synchronous composition point (a
//! session's universe, a job's toolset), and the same handle has to serve an
//! async tool call later. One reader thread owns the child's stdout and pushes
//! complete frames into a channel; one drain thread owns stderr and keeps only
//! its bounded tail; the caller writes a frame and waits for the reply that
//! matches its id, under a deadline. A deadline that passes kills the child —
//! which closes the pipe and ends the reader — so no thread and no process
//! outlives a server that stopped answering.
//!
//! The reader never buffers more than [`MAX_FRAME_BYTES`]: a longer line is
//! discarded as it arrives and reported as an oversized frame, whatever the
//! server writes. stderr is drained to `null` beyond its retained tail, so a
//! chatty server cannot fill a pipe and deadlock itself.

use std::io::Write;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::bounds::{MAX_FRAME_BYTES, MAX_SKIPPED_FRAMES};
use super::process_io::{Line, drain_stderr, read_frames};
use super::stop::{STOPPED, Stop, sweep};
use super::transport::{NOT_PROTOCOL, out_of_time};
use crate::mcp::environment;
use crate::mcp::program::Search;

/// The longest a report waits for an ended server's stderr to drain.
const LAST_WORDS_WAIT: Duration = Duration::from_millis(300);
/// How often a wait for an answer looks whether the server was stopped.
const LOOK: Duration = Duration::from_millis(50);

/// A started server process and the pipes to it.
pub(crate) struct ServerProcess {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    lines: Mutex<Receiver<Line>>,
    stderr: Arc<Mutex<Vec<u8>>>,
    drain: std::thread::JoinHandle<()>,
    /// Serialises a whole request-and-reply exchange. The reader's channel has
    /// one consumer, and one exchange at a time is what makes the id match a
    /// simple equality rather than a table.
    exchange: Mutex<()>,
    /// Whether the process is still believed to be running. Set false by any
    /// transport failure, so a later call fails at once instead of waiting out
    /// another deadline.
    alive: AtomicBool,
    /// Set for a server that can be stopped from outside: it leads its own
    /// process group, and stopping it stops everything it started.
    stop: Option<Arc<Stop>>,
}

impl ServerProcess {
    /// Starts `command` with `args`, the entry's own `env`, the search path
    /// and the few system settings of [`crate::mcp::environment`].
    ///
    /// The environment is cleared first, so a credential the operator's shell
    /// happens to hold does not reach a third-party program by accident. A
    /// program named by its full path has its own folder put first on the
    /// search path ([`crate::mcp::program`]).
    pub(crate) fn spawn(
        command: &str,
        args: &[String],
        env: &[(String, String)],
        stop: Option<&Arc<Stop>>,
    ) -> Result<Self, String> {
        let folder = std::env::current_dir().unwrap_or_default();
        let program = crate::mcp::program::resolve(command, &folder, &Search::of_process());
        let own: Vec<String> = env.iter().map(|(key, _)| key.clone()).collect();
        let mut builder = Command::new(&program.run);
        builder
            .args(args)
            .env_clear()
            .envs(environment::of_process(program.path, &own))
            .envs(env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        if stop.is_some() {
            std::os::unix::process::CommandExt::process_group(&mut builder, 0);
        }
        let mut child = builder
            .spawn()
            .map_err(|error| format!("could not start {command:?}: {error}"))?;
        if let Some(stop) = stop {
            saya_harness::proc::contain(&child);
            stop.adopt(child.id());
        }
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| format!("{command:?} started without a stdin pipe"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| format!("{command:?} started without a stdout pipe"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| format!("{command:?} started without a stderr pipe"))?;
        // A tested server is held to a few frames in memory; a session's is
        // drained as it writes, so a large request cannot wait on it.
        let rx = if stop.is_some_and(|stop| stop.is_test()) {
            let (tx, rx) = std::sync::mpsc::sync_channel(4);
            std::thread::spawn(move || read_frames(stdout, |line| tx.send(line).is_ok()));
            rx
        } else {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || read_frames(stdout, |line| tx.send(line).is_ok()));
            rx
        };
        let retained = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&retained);
        let drain = std::thread::spawn(move || drain_stderr(stderr, sink));
        Ok(Self {
            child: Mutex::new(child),
            stdin: Mutex::new(stdin),
            lines: Mutex::new(rx),
            stderr: retained,
            drain,
            exchange: Mutex::new(()),
            alive: AtomicBool::new(true),
            stop: stop.cloned(),
        })
    }

    /// Sends one frame and returns the reply whose id is `id`.
    ///
    /// The whole exchange is one critical section, so a call and a handshake
    /// can never interleave on the same server. Every failure — a write that
    /// cannot complete, an oversized frame, a closed pipe, a deadline that
    /// passes — kills the process and reports what happened; a server that
    /// failed once is never asked again.
    pub(crate) fn exchange(
        &self,
        frame: &[u8],
        id: u64,
        timeout: Duration,
    ) -> Result<Vec<u8>, String> {
        let _serialised = self
            .exchange
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !self.alive.load(Ordering::Acquire) {
            return Err("the server is no longer running".to_owned());
        }
        let deadline = Instant::now() + timeout;
        if let Err(error) = self.write(frame) {
            return Err(self.fail(error));
        }
        let mut skipped = 0usize;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(self.fail(out_of_time(timeout)));
            }
            // Its output may stay open after a stop: something it started can
            // hold it. The end is this side's to make, not to wait for.
            if self.stop.as_ref().is_some_and(|stop| stop.stopped()) {
                return Err(self.fail(STOPPED.to_owned()));
            }
            let received = self
                .lines
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .recv_timeout(remaining.min(LOOK));
            match received {
                Ok(Line::Frame(bytes)) => match serde_json::from_slice::<serde_json::Value>(&bytes)
                {
                    Ok(value) => {
                        if super::protocol::reply_id(&value) == Some(id) {
                            return Ok(bytes);
                        }
                        // A notification, or a reply to something else: a
                        // server may send either, and neither is this call's
                        // answer.
                        skipped += 1;
                        if skipped > MAX_SKIPPED_FRAMES {
                            return Err(self
                                .fail("the server sent no reply, only other messages".to_owned()));
                        }
                    }
                    Err(_) => {
                        return Err(self.fail(NOT_PROTOCOL.to_owned()));
                    }
                },
                Ok(Line::Oversized) => {
                    return Err(self.fail(format!(
                        "the server sent a frame longer than {MAX_FRAME_BYTES} bytes"
                    )));
                }
                Ok(Line::Closed) => {
                    return Err(self.fail("the server closed its output".to_owned()));
                }
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(self.fail("the server's reader stopped".to_owned()));
                }
            }
        }
    }

    /// Writes one frame and flushes it. Public to the client because a
    /// notification has no reply to wait for.
    pub(crate) fn write(&self, frame: &[u8]) -> Result<(), String> {
        let mut stdin = self
            .stdin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        stdin
            .write_all(frame)
            .and_then(|()| stdin.flush())
            .map_err(|error| format!("could not write to the server: {error}"))
    }

    /// Marks the process dead, kills it, and returns the failure to report.
    /// Reaping is the `Child`'s own: `kill` followed by `wait` leaves no
    /// zombie, and the reader thread ends when the pipe closes.
    fn fail(&self, reason: String) -> String {
        self.kill();
        reason
    }

    /// Kills the process if it is still running. Idempotent: a second call
    /// finds it already dead.
    pub(crate) fn kill(&self) {
        if !self.alive.swap(false, Ordering::AcqRel) {
            return;
        }
        let mut child = self
            .child
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // Before the wait: the group's id is this child's, held until it is reaped.
        let group = self.stop.as_ref().and_then(|stop| stop.end());
        let _ = child.kill();
        let _ = child.wait();
        if let Some(group) = group {
            sweep(group);
        }
    }

    /// The bounded tail of what the server wrote to stderr, for a report.
    pub(crate) fn stderr_tail(&self) -> String {
        // A server that just ended may still have its last words in the pipe.
        // Bounded: something it started can hold the pipe open after it.
        if !self.alive.load(Ordering::Acquire) {
            let until = Instant::now() + LAST_WORDS_WAIT;
            while !self.drain.is_finished() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let bytes = self
            .stderr
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        String::from_utf8_lossy(&bytes).trim().to_owned()
    }
}

impl super::transport::Transport for ServerProcess {
    fn exchange(&self, frame: &[u8], id: u64, timeout: Duration) -> Result<Vec<u8>, String> {
        ServerProcess::exchange(self, frame, id, timeout)
    }

    fn notify(&self, frame: &[u8], _timeout: Duration) -> Result<(), String> {
        self.write(frame)
    }

    fn diagnostics(&self) -> String {
        self.stderr_tail()
    }
}

impl Drop for ServerProcess {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(test)]
#[path = "process_env_tests.rs"]
mod env_tests;
