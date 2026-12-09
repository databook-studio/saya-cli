//! Running the system `git` hardened. Nothing here checks a tree out: the
//! repository is bare, every setting comes from this file and not from the
//! user's or the repository's configuration, and hooks, attribute filters and
//! credential helpers have no way in.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use super::FetchError;

const POLL: Duration = Duration::from_millis(20);
/// Most bytes of a failed command's stderr kept for a message.
const STDERR_KEPT: u64 = 1024;
/// Most directory entries examined while sizing the incoming pack.
const MAX_SIZED_ENTRIES: usize = 20_000;

/// How one command is run.
pub(super) struct Run<'a> {
    pub(super) args: &'a [&'a str],
    pub(super) stdin: Option<&'a Path>,
    pub(super) stdout: Option<&'a Path>,
    /// A folder whose growth is bounded while the command runs.
    pub(super) watch: Option<&'a Path>,
}

/// The git runner for one fetch: its settings are fixed at construction.
pub(super) struct Git {
    /// Never read from, never the repository's own: an empty folder the hook
    /// path and the init template point at.
    pub(super) empty: PathBuf,
    pub(super) scratch: PathBuf,
    pub(super) timeout: Duration,
    pub(super) max_pack: u64,
    pub(super) local_transport: bool,
    pub(super) extra_config: Vec<String>,
}

impl Git {
    fn command(&self) -> Command {
        let mut command = Command::new("git");
        command.env_clear();
        for key in [
            "PATH",
            "HOME",
            "USERPROFILE",
            "SystemRoot",
            "SSH_AUTH_SOCK",
            "TMPDIR",
        ] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
        let protocols = if self.local_transport {
            "https:ssh:file"
        } else {
            "https:ssh"
        };
        command
            .env("GIT_CONFIG_GLOBAL", null)
            .env("GIT_CONFIG_SYSTEM", null)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ALLOW_PROTOCOL", protocols)
            .env("GIT_LFS_SKIP_SMUDGE", "1")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("LC_ALL", "C");
        for pair in &self.extra_config {
            command.arg("-c").arg(pair);
        }
        let file = if self.local_transport {
            "always"
        } else {
            "never"
        };
        let hooks = format!("core.hooksPath={}", self.empty.display());
        for pair in [
            hooks.as_str(),
            "gc.auto=0",
            "maintenance.auto=false",
            "core.fsmonitor=false",
            "core.symlinks=false",
            "core.attributesFile=",
            "credential.helper=",
            "transfer.fsckObjects=true",
            "fetch.recurseSubmodules=false",
            "submodule.recurse=false",
            "http.followRedirects=false",
            "protocol.ext.allow=never",
            "protocol.fd.allow=never",
            "protocol.https.allow=always",
            "protocol.ssh.allow=always",
        ] {
            command.arg("-c").arg(pair);
        }
        command.arg("-c").arg(format!("protocol.file.allow={file}"));
        command
    }

    /// Runs one command to the end, or kills it at the deadline or when the
    /// watched folder outgrows the pack cap. Stderr goes to a file, never a pipe
    /// that could fill and stall the child.
    pub(super) fn run(&self, run: &Run<'_>) -> Result<(), FetchError> {
        let err_path = self.scratch.join(format!("stderr-{}", unique()));
        let mut command = self.command();
        command.args(run.args).current_dir(&self.scratch);
        command.stdin(match run.stdin {
            Some(path) => Stdio::from(fs::File::open(path).map_err(io)?),
            None => Stdio::null(),
        });
        command.stdout(match run.stdout {
            Some(path) => Stdio::from(fs::File::create(path).map_err(io)?),
            None => Stdio::null(),
        });
        command.stderr(Stdio::from(fs::File::create(&err_path).map_err(io)?));
        // Its own process group, so a kill reaches the helpers git starts
        // (`index-pack`, the transport) and nothing keeps writing afterwards.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                FetchError::GitMissing
            } else {
                io(error)
            }
        })?;
        let started = Instant::now();
        let status = loop {
            if started.elapsed() >= self.timeout {
                stop(&mut child);
                return Err(FetchError::Timeout);
            }
            if let Some(status) = child.try_wait().map_err(io)? {
                break status;
            }
            if run
                .watch
                .is_some_and(|dir| folder_bytes(dir) > self.max_pack)
            {
                stop(&mut child);
                return Err(FetchError::PackTooLarge);
            }
            std::thread::sleep(POLL);
        };
        // The pack may have landed between two polls.
        if run
            .watch
            .is_some_and(|dir| folder_bytes(dir) > self.max_pack)
        {
            return Err(FetchError::PackTooLarge);
        }
        finish(status, &err_path)
    }
}

/// Kills the command and everything it started, and reaps it.
fn stop(child: &mut std::process::Child) {
    #[cfg(unix)]
    if let Ok(group) = i32::try_from(child.id()) {
        // SAFETY: `kill` with a negative pid signals one process group; the
        // group is the one this child was started as the leader of.
        unsafe {
            libc::kill(-group, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn finish(status: ExitStatus, err_path: &Path) -> Result<(), FetchError> {
    if status.success() {
        return Ok(());
    }
    let mut text = String::new();
    if let Ok(file) = fs::File::open(err_path) {
        let _ = file.take(STDERR_KEPT).read_to_string(&mut text);
    }
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("git failed");
    let clean: String = line
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect();
    Err(FetchError::Git(clean))
}

/// The bytes under `dir`, bounded in the entries it will visit.
pub(super) fn folder_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut visited = 0usize;
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            visited += 1;
            if visited > MAX_SIZED_ENTRIES {
                return u64::MAX;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                pending.push(entry.path());
            } else {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

pub(crate) fn unique() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    format!(
        "{}-{nanos}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

pub(super) fn io(error: std::io::Error) -> FetchError {
    FetchError::Io(error.kind().to_string())
}
