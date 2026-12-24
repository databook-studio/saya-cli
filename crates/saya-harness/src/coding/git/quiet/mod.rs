//! Whether `git`, run in a folder, would run no program the folder names.
//!
//! The answer is read from `git` itself: `git config --list` with each
//! setting's scope, the places `git rev-parse` says it reads from, and the
//! index. None of these runs a program from the repository. Every setting the
//! repository supplies must be one known to be harmless, in it and in every
//! checked-out submodule; anything else, an error, or a command past its bound
//! answers no.
//!
//! The answer is for the command about to run, so nothing is kept.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod keys;
mod layout;
mod run;

use run::Probe;

/// Keeps a monitor from running while the index is read. Not given to the
/// settings listing, which would report it as a setting.
const NO_MONITOR: [&str; 2] = ["-c", "core.fsmonitor=false"];

/// Past this many submodules the answer is no.
const MAX_SUBMODULES: usize = 64;

/// Every `git` call of one answer finishes within this.
const DEADLINE: Duration = Duration::from_secs(5);

/// Whether a read-only `git` command run in `dir`, with the environment `env`,
/// runs nothing named by the repository it finds there. `root` is the folder
/// the user opened: a repository kept anywhere else is not read.
pub fn runs_no_repository_program(
    git: &Path,
    dir: &Path,
    root: &Path,
    env: &[(OsString, OsString)],
) -> bool {
    keys::environment_is_plain(env)
        && answer(
            &Probe {
                git,
                env,
                deadline: Instant::now() + DEADLINE,
            },
            dir,
            root,
        ) == Some(true)
}

fn answer(probe: &Probe<'_>, dir: &Path, root: &Path) -> Option<bool> {
    let root = root.canonicalize().ok()?;
    repository(probe, dir, &root, &[&root], &mut { MAX_SUBMODULES })
}

/// One repository and every submodule `git` would enter from it. `kept` names
/// the directories git data may live in; `left` bounds the submodules.
fn repository(
    probe: &Probe<'_>,
    dir: &Path,
    root: &Path,
    kept: &[&Path],
    left: &mut usize,
) -> Option<bool> {
    // Settings first: what follows reads the repository with them.
    let config = probe.run(
        dir,
        &[
            "config",
            "--list",
            "-z",
            "--show-scope",
            "--show-origin",
            "--includes",
        ],
    )?;
    let Some(settings) = keys::settings(&config, root) else {
        return Some(false);
    };
    let read = |dir: &Path, args: &[&str]| probe.run(dir, &[&NO_MONITOR[..], args].concat());
    // One place a call: a newline in a name cannot then pass for two answers.
    let place = |option: &str| path(dir, line(&read(dir, &["rev-parse", option])?)?);
    let (Some(top), Some(git_dir), Some(common)) = (
        place("--show-toplevel"),
        place("--absolute-git-dir"),
        place("--git-common-dir"),
    ) else {
        return None;
    };
    let (top, git_dir, common) = (&top, &git_dir, &common);
    let data_kept = [git_dir, common]
        .into_iter()
        .all(|place| kept.iter().any(|kept| place.starts_with(kept)))
        || layout::linked_worktree(top, git_dir, common);
    if !top.starts_with(root)
        || !data_kept
        || (settings.names_worktree && !layout::points_back(top, git_dir))
    {
        return Some(false);
    }
    // A status refreshes the index, and that runs one hook.
    let hooks = read(top, &["rev-parse", "--git-path", "hooks"])?;
    let hooks = top.join(line(&hooks)?);
    if layout::has_read_hook(&hooks) {
        return Some(false);
    }
    // A submodule is a repository of its own, with settings of its own.
    let index = read(top, &["ls-files", "--stage", "-z"])?;
    let kept = [kept, &[git_dir.as_path(), common.as_path()]].concat();
    for record in index.split(|byte| *byte == 0) {
        if !record.starts_with(b"160000 ") {
            continue;
        }
        let name = record.splitn(2, |byte| *byte == b'\t').nth(1)?;
        let Some(inner) = layout::entered(&top.join(text(name)?))? else {
            continue;
        };
        let Some(rest) = left.checked_sub(1) else {
            return Some(false);
        };
        *left = rest;
        if !repository(probe, &inner, root, &kept, left)? {
            return Some(false);
        }
    }
    Some(true)
}

fn path(from: &Path, name: &str) -> Option<PathBuf> {
    from.join(name).canonicalize().ok()
}

/// `git`'s one line of output without its newline, and nothing else removed: a
/// name may end in any other byte.
fn line(output: &[u8]) -> Option<&str> {
    text(output.strip_suffix(b"\n")?)
}

fn text(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes).ok()
}

#[cfg(all(test, unix))]
mod tests;
