use std::{
    env,
    ffi::OsString,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

#[allow(clippy::duplicate_mod)] // shared fixture: several test groups link their own copy
#[path = "../support/exec_ready.rs"]
mod exec_ready;

static NEXT: AtomicU64 = AtomicU64::new(0);

pub struct TempRoot(PathBuf);

impl TempRoot {
    pub fn new(label: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "saya-w02-{label}-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn git_executable() -> PathBuf {
    env::split_paths(&env::var_os("PATH").unwrap())
        .map(|dir| dir.join("git"))
        .find(|path| path.is_file())
        .map(|path| fs::canonicalize(path).unwrap())
        .expect("installed Git")
}

pub fn repository(parent: &Path, executable: &Path) -> PathBuf {
    let root = parent.join("repository with spaces");
    fs::create_dir(&root).unwrap();
    let template = format!("--template={}", parent.join("empty-template").display());
    git_home(parent);
    run_git(
        executable,
        parent,
        git_args(&root, &["init", "--quiet", &template]),
    );
    run_git(
        executable,
        parent,
        git_args(&root, &["config", "user.name", "W02 fixture"]),
    );
    run_git(
        executable,
        parent,
        git_args(&root, &["config", "user.email", "w02@example.invalid"]),
    );
    fs::write(root.join("tracked.txt"), b"base\n").unwrap();
    run_git(
        executable,
        parent,
        git_args(&root, &["add", "--", "tracked.txt"]),
    );
    run_git(
        executable,
        parent,
        git_args(&root, &["commit", "--quiet", "-m", "initial"]),
    );
    root
}

pub fn state_root(parent: &Path) -> PathBuf {
    let root = parent.join("application-state");
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    root
}

pub fn git_args(root: &Path, tail: &[&str]) -> Vec<OsString> {
    let mut args = vec![OsString::from("-C"), root.as_os_str().to_owned()];
    args.extend(tail.iter().map(OsString::from));
    args
}

pub fn run_git(
    executable: &Path,
    fixture_root: &Path,
    args: impl IntoIterator<Item = OsString>,
) -> Vec<u8> {
    let home = git_home(fixture_root);
    let hooks = fixture_root.join("empty-hooks");
    let output = Command::new(executable)
        .env_clear()
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env("PATH", executable.parent().expect("Git has a parent"))
        .env("TMPDIR", fixture_root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", home.join("empty.gitconfig"))
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "")
        .env("SSH_ASKPASS", "")
        .env("LC_ALL", "C")
        .env("LANG", "C")
        .arg("-c")
        .arg(format!("core.hooksPath={}", hooks.display()))
        .args(args)
        .output()
        .expect("Git starts");
    assert!(
        output.status.success(),
        "Git fixture command succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

pub fn git_home(fixture_root: &Path) -> PathBuf {
    let home = fixture_root.join("git-home");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(fixture_root.join("empty-hooks")).unwrap();
    fs::create_dir_all(fixture_root.join("empty-template")).unwrap();
    fs::write(home.join("empty.gitconfig"), b"").unwrap();
    home
}

pub fn response_git(
    fixture_root: &Path,
    real_git: &Path,
    command: &str,
    response: &[u8],
) -> PathBuf {
    let (match_test, response_name) = match command {
        "status" => (
            "[ \"$status\" -eq 1 ] && [ \"$branch\" -eq 1 ]",
            "status-response",
        ),
        "worktree" => (
            "[ \"$worktree\" -eq 1 ] && [ \"$list\" -eq 1 ]",
            "worktree-response",
        ),
        _ => panic!("only fixed inventory request responses are supported"),
    };
    let response_path = fixture_root.join(response_name);
    fs::write(&response_path, response).unwrap();
    let wrapper = fixture_root.join("git-response-wrapper");
    let response_path = shell_quote(response_path.to_str().expect("fixture path is UTF-8"));
    let real_git = shell_quote(real_git.to_str().expect("Git path is UTF-8"));
    let script = format!(
        "#!/bin/sh\nstatus=0\nbranch=0\nworktree=0\nlist=0\nfor arg do\n  case \"$arg\" in\n    status) status=1 ;;\n    --branch) branch=1 ;;\n    worktree) worktree=1 ;;\n    list) list=1 ;;\n  esac\ndone\nif {match_test}; then\n  exec /bin/cat {response_path}\nfi\nexec {real_git} \"$@\"\n"
    );
    write_executable(&wrapper, script.as_bytes());
    wrapper
}

/// A Git that reports `version` for `--version` and delegates everything else
/// to the real Git, recording each invocation's arguments and environment.
/// When `old` is set, receiving `--no-lazy-fetch` fails the way Git 2.34 does.
pub fn versioned_git(
    fixture_root: &Path,
    real_git: &Path,
    version: &str,
    old: bool,
) -> (PathBuf, PathBuf) {
    let log = fixture_root.join("git-compatibility-log");
    let wrapper = fixture_root.join("git-version-wrapper");
    let log_literal = shell_quote(log.to_str().expect("fixture path is UTF-8"));
    let real_git = shell_quote(real_git.to_str().expect("Git path is UTF-8"));
    let version = shell_quote(version);
    let old = if old { "1" } else { "0" };
    let script = format!(
        "#!/bin/sh\nlog={log_literal}\nreal={real_git}\nversion={version}\nold={old}\n\
         is_version=0\nhas_flag=0\nhas_worktree=0\nhas_list=0\nhas_z=0\nfor arg do\n  case \"$arg\" in\n    --version) is_version=1 ;;\n    --no-lazy-fetch) has_flag=1 ;;\n    worktree) has_worktree=1 ;;\n    list) has_list=1 ;;\n    -z) has_z=1 ;;\n  esac\n  printf 'arg=%s\\n' \"$arg\" >> \"$log\"\ndone\n\
         printf 'env=%s\\n' \"${{GIT_NO_LAZY_FETCH:-unset}}\" >> \"$log\"\n\
         if [ \"$has_flag\" -eq 1 ]; then printf 'flag=yes\\n' >> \"$log\"; else printf 'flag=no\\n' >> \"$log\"; fi\n\
         if [ \"$has_worktree\" -eq 1 ] && [ \"$has_list\" -eq 1 ] && [ \"$has_z\" -eq 1 ]; then printf 'worktree_list_z=yes\\n' >> \"$log\"; else printf 'worktree_list_z=no\\n' >> \"$log\"; fi\n\
         if [ \"$is_version\" -eq 1 ]; then\n  printf 'git version %s\\n' \"$version\"\n  exit 0\nfi\n\
         if [ \"$old\" -eq 1 ] && [ \"$has_flag\" -eq 1 ]; then\n  printf 'unknown option: --no-lazy-fetch\\n' >&2\n  exit 129\nfi\n\
         # The modern-only option has been recorded above. Drop it from what\n\
         # the host git receives: the host may be older than the version this\n\
         # wrapper claims to be, and would reject it.\n\
         n=$#\ni=0\nwhile [ \"$i\" -lt \"$n\" ]; do\n  i=$((i+1))\n  arg=$1\n  shift\n  if [ \"$arg\" = \"--no-lazy-fetch\" ]; then continue; fi\n  set -- \"$@\" \"$arg\"\ndone\n\
         exec \"$real\" \"$@\"\n"
    );
    write_executable(&wrapper, script.as_bytes());
    (wrapper, log)
}

pub fn delayed_git(fixture_root: &Path, real_git: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let wrapper = fixture_root.join("git-delayed-wrapper");
    let marker = fixture_root.join("git-dir-request-count");
    let pids = fixture_root.join("git-dir-request-pids");
    let marker_literal = shell_quote(marker.to_str().expect("fixture path is UTF-8"));
    let pids_literal = shell_quote(pids.to_str().expect("fixture path is UTF-8"));
    let real_git = shell_quote(real_git.to_str().expect("Git path is UTF-8"));
    let script = format!(
        "#!/bin/sh\ndelay=0\nfor arg do\n  if [ \"$arg\" = \"--absolute-git-dir\" ]; then delay=1; fi\ndone\nif [ \"$delay\" -eq 1 ]; then\n  printf x >> {marker_literal}\n  /bin/sleep 3 &\n  child=$!\n  printf '%s %s\\n' \"$$\" \"$child\" >> {pids_literal}\n  wait \"$child\"\nfi\nexec {real_git} \"$@\"\n"
    );
    write_executable(&wrapper, script.as_bytes());
    (wrapper, marker, pids)
}

pub async fn wait_group_gone(pgid: u32) -> bool {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if unsafe { libc::killpg(pgid as libc::pid_t, 0) } != 0
                && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
            {
                break true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or(false)
}

/// The argument every wrapper answers with an immediate exit, so the first
/// execution of a freshly written file can happen here instead of inside the
/// service's ten-second Git read timeout.
const WARMUP_ARGUMENT: &str = "--saya-fixture-warmup";

/// Writes an executable wrapper that is safe to exec immediately (see
/// `exec_ready`). A thread that forks while the file is open for writing
/// leaves its child holding a write descriptor until that child execs, and
/// exec of the wrapper then fails with ETXTBSY on Linux.
///
/// The first execution of a new file can also queue behind every other new
/// executable on the machine (macOS assesses each one once, system-wide), so
/// under load it may take longer than the service's read timeout. The wrapper
/// is executed once here, before any service sees it, and answers the warm-up
/// argument without doing anything else.
fn write_executable(path: &Path, body: &[u8]) {
    let guard = format!("[ \"$1\" = '{WARMUP_ARGUMENT}' ] && exit 0\n");
    let body = String::from_utf8_lossy(body).replacen('\n', &format!("\n{guard}"), 1);
    fs::write(path, body.as_bytes()).expect("temporary helper writes");
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .expect("temporary helper is executable");
    exec_ready::wait_until_exec_ready(path);
    let warmed = Command::new(path)
        .arg(WARMUP_ARGUMENT)
        .stdin(std::process::Stdio::null())
        .status()
        .expect("temporary helper starts");
    assert!(warmed.success(), "temporary helper answers the warm-up");
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}
