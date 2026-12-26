//! What the reader process gives up before it reads a stranger's file.
//!
//! On Unix it lowers its own limits: with no descriptor left to hand out it
//! can open neither a file nor a socket, it can write to no file, and it can
//! start no process. On Linux it can start no thread either (these two do not
//! hold for root), and its address space is capped. Windows has no such limits;
//! there the parent's job object bounds memory and lifetime, and allows no
//! second process.

use serde::{Deserialize, Serialize};

/// What the reader can still do, asked by the tests.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Reach {
    /// The names the process sees, never their values.
    pub environment: Vec<String>,
    pub opens_files: bool,
    pub opens_sockets: bool,
    pub starts_processes: bool,
    pub starts_threads: bool,
}

#[cfg(unix)]
pub(crate) fn this_process() {
    use super::limits::READ_SECONDS;

    let lower = |resource, value: libc::rlim_t| {
        let limit = libc::rlimit {
            rlim_cur: value,
            rlim_max: value,
        };
        // SAFETY: a plain system call reading a struct that outlives it.
        // A refusal leaves the limit as it was; the parent's bounds hold.
        unsafe { libc::setrlimit(resource, &limit) };
    };
    // Standard input, output and error are already open.
    lower(libc::RLIMIT_NOFILE, 3);
    lower(libc::RLIMIT_FSIZE, 0);
    lower(libc::RLIMIT_CORE, 0);
    lower(libc::RLIMIT_NPROC, 0);
    lower(libc::RLIMIT_CPU, READ_SECONDS + 5);
    #[cfg(target_os = "linux")]
    lower(
        libc::RLIMIT_AS,
        super::limits::MAX_MEMORY_BYTES as libc::rlim_t,
    );
}

#[cfg(not(unix))]
pub(crate) fn this_process() {}

pub(crate) fn report() -> Reach {
    let program = std::env::current_exe().ok();
    Reach {
        environment: std::env::vars_os()
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect(),
        opens_files: program
            .as_ref()
            .is_some_and(|path| std::fs::File::open(path).is_ok()),
        opens_sockets: std::net::UdpSocket::bind("127.0.0.1:0").is_ok(),
        starts_processes: starts_a_process(program),
        starts_threads: std::thread::Builder::new()
            .spawn(|| {})
            .is_ok_and(|thread| thread.join().is_ok()),
    }
}

/// The plain system call: starting a program would fail for want of a
/// descriptor first, and prove less.
#[cfg(unix)]
fn starts_a_process(_: Option<std::path::PathBuf>) -> bool {
    // SAFETY: the child calls nothing but `_exit`, and the parent reaps it.
    unsafe {
        match libc::fork() {
            0 => libc::_exit(0),
            -1 => false,
            child => {
                libc::waitpid(child, std::ptr::null_mut(), 0);
                true
            }
        }
    }
}

#[cfg(not(unix))]
fn starts_a_process(program: Option<std::path::PathBuf>) -> bool {
    use std::process::{Command, Stdio};
    let Some(program) = program else { return false };
    let started = Command::new(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    started.is_ok_and(|mut child| child.wait().is_ok())
}
