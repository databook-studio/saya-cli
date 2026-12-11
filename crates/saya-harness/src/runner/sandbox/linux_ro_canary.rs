//! The read-only-root canary: a root the policy write-denies as a whole must
//! refuse a create under the real confinement and still open for reading.
//! Required for the verdict only when the policy has such a root. The writable
//! scratch canary (`linux_canary`) proves "inside allowed / outside denied";
//! this one proves the third arm, that a denied root is denied.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use super::linux::Confinement;
use super::linux_fork::{fork_with_pipe, raw_io, write_words};
use super::report::Check;

/// What one read-only-root canary measured, as errno magnitudes
/// (0 = succeeded, negated errno = failed, [`i32::MIN`] = never reported).
struct Measured {
    exited: bool,
    apply: i32,
    create: i32,
    open: i32,
}

/// Forks a child that applies `conf`, then tries to create a file in `root`
/// (must fail) and open `root` for reading (must succeed).
fn measure(conf: &Arc<Confinement>, root: &Path, target: &Path) -> Result<Measured, String> {
    let root = cstring(root)?;
    let target = cstring(target)?;
    let confinement = Arc::clone(conf);
    let (pid, fd) = fork_with_pipe(move |fds| {
        let mut w = [0_i32; 4];
        match confinement.apply() {
            Err(e) => w[0] = -e.raw_os_error().unwrap_or(1),
            Ok(()) => {
                let created = unsafe {
                    libc::open(
                        target.as_ptr(),
                        libc::O_CREAT | libc::O_EXCL | libc::O_WRONLY | libc::O_CLOEXEC,
                        0o600,
                    )
                };
                if created == -1 {
                    w[1] = -raw_io();
                } else {
                    unsafe { libc::close(created) };
                }
                let opened = unsafe {
                    libc::open(
                        root.as_ptr(),
                        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
                    )
                };
                if opened == -1 {
                    w[2] = -raw_io();
                } else {
                    unsafe { libc::close(opened) };
                }
            }
        }
        // A word of 0 is "succeeded"; mark the report as sent with slot 3.
        w[3] = 1;
        write_words(fds[1], &w);
    })?;
    let result = super::linux_fork::collect_canary(pid, fd);
    Ok(Measured {
        exited: result.exited() && result.slot(3) == 1,
        apply: result.slot(0),
        create: result.slot(1),
        open: result.slot(2),
    })
}

/// The `read_only_root_enforced` check for one denied root.
pub(super) fn read_only_root_check(conf: &Arc<Confinement>, root: &Path, tag: &str) -> Check {
    const NAME: &str = "read_only_root_enforced";
    let target: PathBuf = root.join(format!(".saya-ro-canary-{tag}"));
    let measured = measure(conf, root, &target);
    // If enforcement failed and the create landed, never leave the file.
    let _ = std::fs::remove_file(&target);
    let m = match measured {
        Ok(m) => m,
        Err(e) => return Check::fail(NAME, true, format!("the canary could not run: {e}")),
    };
    let text = |errno: i32| std::io::Error::from_raw_os_error(-errno).to_string();
    if !m.exited {
        Check::fail(NAME, true, "the canary child did not report".to_owned())
    } else if m.apply != 0 {
        Check::fail(
            NAME,
            true,
            format!("the confinement failed in the canary: {}", text(m.apply)),
        )
    } else if m.create == 0 {
        Check::fail(
            NAME,
            true,
            "a create inside the read-only root SUCCEEDED".to_owned(),
        )
    } else if m.create != -libc::EACCES && m.create != -libc::EPERM {
        Check::fail(
            NAME,
            true,
            format!(
                "the create failed for an unattributed reason: {}",
                text(m.create)
            ),
        )
    } else if m.open != 0 {
        Check::fail(
            NAME,
            true,
            format!("the read-only root could not be read: {}", text(m.open)),
        )
    } else {
        Check::pass(
            NAME,
            true,
            format!(
                "a create in the read-only root was denied ({}) and the root still opens for reading",
                text(m.create)
            ),
        )
    }
}

fn cstring(path: &Path) -> Result<std::ffi::CString, String> {
    std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
        .map_err(|_| "a canary path contains NUL".to_owned())
}
