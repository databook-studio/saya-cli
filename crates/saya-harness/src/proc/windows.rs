//! Windows process-tree termination for the shared process wait path.

use std::{ffi::OsString, io, os::windows::ffi::OsStringExt as _, path::PathBuf, process::Command};

const ERROR_INVALID_PARAMETER: u32 = 87;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CloseHandle(handle: isize) -> i32;
    fn GetLastError() -> u32;
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    fn OpenProcess(access: u32, inherit_handle: i32, process_id: u32) -> isize;
}

/// Kills `pid` and its tree: through its job object when it has one, else
/// through `taskkill.exe` (see [`kill_with_taskkill`]).
pub(super) fn kill_process_tree(pid: u32) -> io::Result<()> {
    super::windows_job::kill_tree(pid, kill_with_taskkill)
}

/// Kills `pid` and descendants through the Windows-supplied `taskkill.exe`.
/// A nonzero `taskkill` result is accepted only if the child exited in the
/// race before the command inspected it; other cleanup failures are returned
/// so the timeout path does not wait forever for a still-running child.
fn kill_with_taskkill(pid: u32) -> io::Result<()> {
    let taskkill = system_taskkill().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "Windows system taskkill.exe is unavailable",
        )
    })?;
    let status = Command::new(taskkill)
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .status()?;
    if status.success() || process_is_gone(pid) {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "taskkill failed while terminating process tree {pid}: {status}"
    )))
}

/// The Windows default program search path: the system directory, the
/// Windows directory, and the WMI tools directory. Used when a child would
/// otherwise receive no `PATH` at all, which a normal Windows process never
/// sees.
pub fn default_search_path() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned());
    let system = format!(r"{root}\System32");
    format!(r"{system};{root};{system}\Wbem")
}

/// The Windows command processor the workspace shell execs. It is located
/// through the system directory, never `PATH`, `ComSpec`, or the current
/// directory, all of which a caller can influence.
pub(crate) fn system_shell() -> PathBuf {
    system_executable("cmd.exe").unwrap_or_else(|| PathBuf::from("cmd.exe"))
}

/// Locates `taskkill.exe` through the Windows API, never `PATH` or the
/// current directory, both of which a host-path caller can influence.
fn system_taskkill() -> Option<PathBuf> {
    system_executable("taskkill.exe")
}

/// One executable in the Windows system directory.
fn system_executable(name: &str) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 32_768];
    let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    if length == 0 || length as usize >= buffer.len() {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&buffer[..length as usize])).join(name))
}

/// `taskkill` returns nonzero when a concurrently exiting process has already
/// disappeared. Distinguish that harmless race from a live process that the
/// command failed to terminate.
fn process_is_gone(pid: u32) -> bool {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle == 0 {
        return unsafe { GetLastError() } == ERROR_INVALID_PARAMETER;
    }
    let _ = unsafe { CloseHandle(handle) };
    false
}
