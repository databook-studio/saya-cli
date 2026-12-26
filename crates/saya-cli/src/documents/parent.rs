//! Starting the reader process and holding it to its bounds. Nothing the
//! reader does can hang, flood or grow this process: it is killed and reaped.

use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use super::child::{Answer, SUBCOMMAND};
use super::limits::{
    MAX_ANSWER_BYTES, MAX_MEMORY_BYTES, MAX_NOTES, MAX_PAGES, MAX_TEXT_BYTES, READ_SECONDS,
};
use super::{Document, Refusal};

/// How often the child is looked at, its memory with it.
const TICK: Duration = Duration::from_millis(10);

/// Asks a read to end: the reader is killed and the read answers
/// [`Refusal::Stopped`].
#[derive(Debug, Clone, Default)]
pub(crate) struct Stop(Arc<AtomicBool>);

impl Stop {
    pub(crate) fn now(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(crate) fn asked(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// The program that reads, and what it may use.
pub(crate) struct Reader {
    pub program: PathBuf,
    pub arguments: Vec<String>,
    pub time: Duration,
    pub answer_bytes: usize,
    pub memory_bytes: u64,
}

impl Reader {
    fn of(program: PathBuf) -> Self {
        Self {
            program,
            arguments: vec![SUBCOMMAND.to_string()],
            time: Duration::from_secs(READ_SECONDS),
            answer_bytes: MAX_ANSWER_BYTES,
            memory_bytes: MAX_MEMORY_BYTES,
        }
    }

    pub(crate) fn read(&self, bytes: Vec<u8>, stop: &Stop) -> Result<Document, Refusal> {
        let answer = self.answer(bytes, stop)?;
        match serde_json::from_slice(&answer).map_err(|_| Refusal::Broken)? {
            Answer::Refused(refusal) => Err(refusal),
            // The bounds hold here too, whatever the child says.
            Answer::Read(document) => within_bounds(document),
        }
    }

    fn answer(&self, bytes: Vec<u8>, stop: &Stop) -> Result<Vec<u8>, Refusal> {
        let mut child = self.command().spawn().map_err(|_| Refusal::Broken)?;
        #[cfg(windows)]
        if !saya_harness::proc::contain_alone(&child, self.memory_bytes) {
            // Nothing else bounds its memory there.
            kill(&mut child);
            return Err(Refusal::Broken);
        }
        let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            kill(&mut child);
            return Err(Refusal::Broken);
        };
        // A child that does not read must not block us.
        std::thread::spawn(move || input.write_all(&bytes));
        let most = self.answer_bytes;
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let mut answer = Vec::new();
            let read = output.take(most as u64 + 1).read_to_end(&mut answer);
            let _ = send.send(read.map(|_| answer));
        });
        let done = self.watch(&mut child, &receive, stop);
        kill(&mut child);
        done
    }

    /// Waits for the whole answer and a clean exit, inside the bounds.
    fn watch(
        &self,
        child: &mut Child,
        receive: &mpsc::Receiver<std::io::Result<Vec<u8>>>,
        stop: &Stop,
    ) -> Result<Vec<u8>, Refusal> {
        let started = Instant::now();
        let mut answer = None;
        loop {
            if answer.is_none()
                && let Ok(read) = receive.try_recv()
            {
                let read = read.map_err(|_| Refusal::Broken)?;
                if read.len() > self.answer_bytes {
                    return Err(Refusal::TooMuchText);
                }
                answer = Some(read);
            }
            if let Some(status) = child.try_wait().map_err(|_| Refusal::Broken)? {
                if !status.success() {
                    return Err(Refusal::Broken);
                }
                if let Some(answer) = answer.take() {
                    return Ok(answer);
                }
            }
            if started.elapsed() > self.time {
                return Err(Refusal::Slow);
            }
            if stop.asked() {
                return Err(Refusal::Stopped);
            }
            if super::watch::memory_of(child.id()).is_some_and(|used| used > self.memory_bytes) {
                return Err(Refusal::Swells);
            }
            std::thread::sleep(TICK);
        }
    }

    fn command(&self) -> Command {
        let mut command = super::watch::confined(&self.program);
        command
            .args(&self.arguments)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            command.current_dir("/").process_group(0);
        }
        // Windows will not start every program without this one.
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
        command
    }
}

/// Kills the child and whatever it started, and reaps it.
fn kill(child: &mut Child) {
    // On Unix the number of a reaped child may already be another process's.
    // On Windows it is ours while `child` lives, and its job is given back here.
    let reaped = matches!(child.try_wait(), Ok(Some(_)));
    if cfg!(windows) || !reaped {
        let _ = saya_harness::proc::kill_process_group(child.id());
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// The bounds the reader keeps, held again on what it answered.
fn within_bounds(document: Document) -> Result<Document, Refusal> {
    let pages = document.pages.len();
    let text: usize = document.pages.iter().map(String::len).sum();
    if pages > MAX_PAGES || text > MAX_TEXT_BYTES {
        return Err(Refusal::TooMuchText);
    }
    let on_a_page = |page: usize| (1..=pages).contains(&page);
    let sound = pages > 0
        && document.notes.len() <= MAX_NOTES
        && (document.notes.iter()).all(|note| note.page.is_none_or(on_a_page));
    if sound {
        Ok(document)
    } else {
        Err(Refusal::Broken)
    }
}

/// The text of one document, page by page, read by a process of its own. It
/// blocks until the reader answers, is stopped or passes one of its bounds.
pub(crate) fn read(bytes: Vec<u8>, stop: &Stop) -> Result<Document, Refusal> {
    // A test binary is not the program: it reads in this process, and the
    // process boundary is checked against the real one.
    if cfg!(test) {
        let read = super::reader::read(bytes);
        return if stop.asked() {
            Err(Refusal::Stopped)
        } else {
            read
        };
    }
    let program = std::env::current_exe().map_err(|_| Refusal::Broken)?;
    Reader::of(program).read(bytes, stop)
}

#[cfg(all(test, unix))]
mod tests;
