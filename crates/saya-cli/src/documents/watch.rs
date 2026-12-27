//! What the system can add around the reader process.

use std::path::Path;
use std::process::Command;

/// A command for `program`. On macOS it runs under a sandbox that denies the
/// network, every file write and starting another process, where the system
/// allows one to be applied. Elsewhere the program's own limits stand alone.
#[cfg(target_os = "macos")]
pub(super) fn confined(program: &Path) -> Command {
    const SANDBOX: &str = "/usr/bin/sandbox-exec";
    const PROFILE: &str =
        "(version 1)(allow default)(deny network*)(deny file-write*)(deny process-fork)";
    static APPLIES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // Inside another sandbox a second one may be refused.
    let applies = *APPLIES.get_or_init(|| {
        Command::new(SANDBOX)
            .args(["-p", PROFILE, "/usr/bin/true"])
            .env_clear()
            .output()
            .is_ok_and(|out| out.status.success())
    });
    if !applies {
        return Command::new(program);
    }
    let mut command = Command::new(SANDBOX);
    command.args(["-p", PROFILE]).arg(program);
    command
}

#[cfg(not(target_os = "macos"))]
pub(super) fn confined(program: &Path) -> Command {
    Command::new(program)
}

/// The memory a process holds, looked at by the parent. It is the only bound on
/// macOS, which enforces no address-space limit; Linux and Windows enforce one
/// themselves.
#[cfg(target_os = "macos")]
pub(super) fn memory_of(pid: u32) -> Option<u64> {
    let pid = libc::c_int::try_from(pid).ok()?;
    // SAFETY: the struct is plain data that the call fills in; the pointer
    // is to it and it outlives the call.
    let usage = unsafe {
        let mut usage: libc::rusage_info_v2 = std::mem::zeroed();
        let pointer = (&raw mut usage).cast::<libc::rusage_info_t>();
        if libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, pointer) != 0 {
            return None;
        }
        usage
    };
    Some(usage.ri_phys_footprint)
}

#[cfg(target_os = "linux")]
pub(super) fn memory_of(pid: u32) -> Option<u64> {
    let counts = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let held: u64 = counts.split_whitespace().nth(1)?.parse().ok()?;
    // SAFETY: a plain system call with no pointer.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    Some(held * u64::try_from(page).ok()?)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(super) fn memory_of(_pid: u32) -> Option<u64> {
    None
}
