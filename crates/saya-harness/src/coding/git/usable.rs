//! Whether this machine has a git that runs. Many do not: a Windows machine
//! without Git, or a Mac without the developer tools, whose `/usr/bin/git` is a
//! stub that opens an installer dialog. The answer is found once per process,
//! within a bound, and everything that needs git asks it here.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// What a surface says when a step needs git and there is none.
pub const NOT_INSTALLED: &str = "git is not installed";

/// The executable path that states there is no git: [`super::GitService`] takes
/// it and refuses every git step with [`NOT_INSTALLED`].
pub const NO_GIT: &str = "";

const PROBE_LIMIT: Duration = Duration::from_secs(5);

#[cfg(windows)]
const NAMES: &[&str] = &["git.exe", "git.cmd", "git.bat"];
#[cfg(not(windows))]
const NAMES: &[&str] = &["git"];

/// The git on `PATH` that answers, probed once.
pub fn usable_git() -> Option<&'static Path> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| find_usable_git(&std::env::var_os("PATH")?))
        .as_deref()
}

/// The first candidate on `path` that answers `--version`.
pub fn find_usable_git(path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .flat_map(|directory| NAMES.iter().map(move |name| directory.join(name)))
        .filter(|candidate| candidate.is_file())
        .filter_map(|candidate| candidate.canonicalize().ok())
        .find(|candidate| !installer_stub(candidate, developer_dir) && answers(candidate))
}

/// Whether running `git` would only open the macOS installer: it is the system
/// stub and no developer directory holds the real one.
fn installer_stub(git: &Path, developer_dir: impl FnOnce() -> Option<PathBuf>) -> bool {
    cfg!(target_os = "macos")
        && git == Path::new("/usr/bin/git")
        && !developer_dir().is_some_and(|dir| dir.join("usr/bin/git").is_file())
}

/// The active developer directory, which asking for opens no dialog.
fn developer_dir() -> Option<PathBuf> {
    let mut command = Command::new("/usr/bin/xcode-select");
    command.arg("--print-path");
    bounded(command).map(|out| PathBuf::from(out.trim()))
}

fn answers(git: &Path) -> bool {
    let mut command = Command::new(git);
    command.arg("--version");
    bounded(command).is_some_and(|out| out.starts_with("git version"))
}

/// The standard output of a command that succeeds within the bound.
fn bounded(mut command: Command) -> Option<String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if started.elapsed() < PROBE_LIMIT => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    // A version line or a path: it fits the pipe, so the child never blocked.
    std::io::Read::read_to_string(
        &mut std::io::Read::take(child.stdout.take()?, 4096),
        &mut out,
    )
    .ok()?;
    Some(out)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn folder_with_git(label: &str, script: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("saya-git-probe-{label}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let git = folder.join("git");
        std::fs::write(&git, script).unwrap();
        std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
        folder
    }

    #[test]
    fn a_git_that_fails_or_says_nothing_useful_is_not_usable() {
        for (label, script) in [
            ("fails", "#!/bin/sh\nexit 1\n"),
            ("noise", "#!/bin/sh\necho hello\n"),
        ] {
            let folder = folder_with_git(label, script);
            assert_eq!(find_usable_git(folder.as_os_str()), None, "{label}");
            let _ = std::fs::remove_dir_all(folder);
        }
        assert_eq!(find_usable_git(OsStr::new("/nowhere")), None);
    }

    #[test]
    fn a_later_git_that_answers_is_taken() {
        let broken = folder_with_git("broken", "#!/bin/sh\nexit 1\n");
        let good = folder_with_git("good", "#!/bin/sh\necho git version 2.45.0\n");
        let path = std::env::join_paths([&broken, &good]).unwrap();
        let expected = good.join("git").canonicalize().unwrap();
        assert_eq!(find_usable_git(&path), Some(expected));
        let _ = std::fs::remove_dir_all(broken);
        let _ = std::fs::remove_dir_all(good);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_system_stub_is_not_run_without_developer_tools() {
        let stub = Path::new("/usr/bin/git");
        assert!(installer_stub(stub, || None));
        assert!(installer_stub(stub, || Some(PathBuf::from("/nowhere"))));
        let tools = folder_with_git("tools", "");
        std::fs::create_dir_all(tools.join("usr/bin")).unwrap();
        std::fs::write(tools.join("usr/bin/git"), "").unwrap();
        assert!(!installer_stub(stub, || Some(tools.clone())));
        assert!(!installer_stub(Path::new("/opt/git"), || None));
        let _ = std::fs::remove_dir_all(tools);
    }
}
