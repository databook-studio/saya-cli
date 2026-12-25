//! The vetted read-only set: the commands whose every part only reads, so an
//! asking mode can run them without putting the question to the operator.
//!
//! The set is decided by *parsing* the command with the same reading the deny
//! side uses ([`super::scan`] and [`super::resolve`]) — never by a prefix or a
//! substring match. A command qualifies only when every segment does:
//!
//! - every segment resolves to the program it really runs, unchanged by the
//!   reading: a leading `NAME=value`, a wrapper (`env`, `xargs`, `timeout`,
//!   `sudo`, …), a subshell opener, or a path would be stripped or rewritten,
//!   so a segment the reading changes keeps asking;
//! - the program is one of the catalogue's set, or `git` given a vetted
//!   subcommand (see [`catalogue`]), and no argument it is given
//!   writes, follows, or runs a program;
//! - nothing in the command is a command or process substitution, a heredoc,
//!   an unbalanced quote, or an output redirect to anything but an fd
//!   duplication or `/dev/null`. A pipeline or a chain of `&&`, `||`, `;`
//!   qualifies because every one of its segments does.
//!
//! This skips a question; it does not widen what a shell may reach. A host
//! call still runs under the lane rules, a sandboxed call still runs in the
//! sandbox, the deny list still refuses first, and the modes that decide for
//! themselves (`bypass`, `read-only`, `never`) are read exactly as before.
//!
//! The set is about the command line, not about what a program's own
//! configuration makes it do: a repository's `git` configuration can name a
//! filter, exactly as a `make` target names its own commands — which is why
//! only `git` spellings that cannot page, exec, or write are vetted
//! ([`catalogue`]), why a pager, which needs a terminal this capture never is,
//! is refused outright, and why a `git` spelling is read against the
//! repository's own configuration ([`repository`]).
//!
//! A command is a statement about what a program *does*; the set is a claim
//! about what it *reads*. The two meet on the command line: a vetted command
//! names only paths inside the workspace that the workspace tools would also
//! read ([`paths`]), carries no expansion or unquoted glob the shell would
//! perform, and reads no tree of hidden files.

use std::path::{Path, PathBuf};

use super::resolve::resolve;
use super::scan::{Scan, Sep, scan, tokens};
use super::words::readings;

mod catalogue;
mod paths;
mod place;
mod reach;
mod why;

use catalogue::{GIT, SET, git_dirs, git_qualifies};
pub use place::ShellPlace;
use reach::Reading;
pub use why::why_asks;

/// The switch that offers the set: `[permissions] read_only_commands`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReadOnlySet {
    /// The vetted read-only commands run without asking. The default.
    #[default]
    On,
    /// Nothing is vetted: every command is put to the operator as it was
    /// before the set existed.
    Off,
}

impl ReadOnlySet {
    /// Whether the set may answer for a command.
    pub(super) fn permits(self) -> bool {
        matches!(self, Self::On)
    }
}

/// Whether every part of the command only reads, in the place it would run.
/// `cd` is the leading directory change the scanner stripped, with the
/// separator that followed it.
pub(super) fn qualifies(scan: &Scan, place: &ShellPlace<'_>, cd: Option<&(String, Sep)>) -> bool {
    // The shapes that make the written command not the command that runs: a
    // substitution, an expansion, an unquoted glob, an unbalanced quote, an
    // unsafe redirect.
    if scan.substitution || scan.unbalanced || scan.unsafe_redirect || scan.expansion {
        return false;
    }
    if scan.glob || scan.unknown {
        return false;
    }
    if place.path_is_relative() {
        return false;
    }
    let Some((root, dir)) = start(place, cd) else {
        return false;
    };
    scan.segments
        .iter()
        .all(|segment| segment_qualifies(segment, place, &root, &dir))
}

/// The resolved root, and the directory inside it the command starts in.
fn start(place: &ShellPlace<'_>, cd: Option<&(String, Sep)>) -> Option<(PathBuf, PathBuf)> {
    let root = place.root?.canonicalize().ok()?;
    let mut dir = root.clone();
    if let Some(workdir) = place.workdir.filter(|workdir| !workdir.is_empty()) {
        dir = reach::directory(&root, &dir, workdir)?;
    }
    if let Some((target, after)) = cd {
        // After anything but `&&` the rest may run where the `cd` did not go.
        if *after != Sep::And || (place.cdpath && !target.starts_with(['.', '/'])) {
            return None;
        }
        dir = if Path::new(target).has_root() {
            let target = Path::new(target).canonicalize().ok()?;
            (target.starts_with(&root) && target.is_dir()).then_some(target)?
        } else {
            reach::directory(&root, &dir, target)?
        };
    }
    Some((root, dir))
}

/// Every name the set would read as a path in `command`, in the spelling the
/// command gives it.
///
/// The set's own path rule is [`crate::sensitive::sensitive_path`] — the one
/// list a configuration crate can state. A front that can also see the
/// workspace's private-path screen (the redactor, the session store) asks this
/// for the names a command carries, and refuses the question-skipping answer for
/// one of them. It is the same reading the decision itself uses
/// ([`paths::spellings`] over every segment's arguments), never a second list.
pub fn named_paths(command: &str) -> Vec<String> {
    scan(command)
        .segments
        .iter()
        .flat_map(|segment| {
            // The program is not a path: the arguments are what a vetted command
            // may read.
            readings(segment, cfg!(windows))
                .unwrap_or_else(|| vec![tokens(segment)])
                .into_iter()
                .flat_map(|words| words.into_iter().skip(1))
                .flat_map(|argument| {
                    paths::spellings(&argument)
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether one segment only reads: the program it really runs is the program
/// written, that program is vetted with these arguments, every path the
/// arguments name stays inside the folder once resolved, and — for `git` — the
/// repository itself names no program.
fn segment_qualifies(segment: &str, place: &ShellPlace<'_>, root: &Path, dir: &Path) -> bool {
    // `cmd.exe` expands these inside quotes too, to text the command never
    // stated; a `%` needs a second one.
    if cfg!(windows) && (segment.contains('!') || segment.matches('%').count() > 1) {
        return false;
    }
    readings(segment, cfg!(windows)).is_some_and(|readings| {
        readings
            .into_iter()
            .all(|raw| words_qualify(raw, place, root, dir))
    })
}

/// The rest of the question, for one reading of the segment's words.
fn words_qualify(raw: Vec<String>, place: &ShellPlace<'_>, root: &Path, dir: &Path) -> bool {
    // The deny side's own reading. Whatever it changes — an assignment, a
    // wrapper, an opener, a path — is a program the segment does not name.
    if resolve(raw.clone()) != raw {
        return false;
    }
    let Some((program, arguments)) = raw.split_first() else {
        return false;
    };
    if !paths::vetted(arguments) || (cfg!(windows) && shadowed(&[root, dir], program)) {
        return false;
    }
    if place.path_finds_in(root, program) {
        return false;
    }
    if program == GIT {
        if !git_qualifies(arguments) {
            return false;
        }
        let mut start = dir.to_path_buf();
        for part in git_dirs(arguments) {
            let Some(next) = reach::directory(root, &start, part) else {
                return false;
            };
            start = next;
        }
        let reading = Reading {
            no_directories: false,
            revisions: true,
        };
        return reach::within(place, root, &start, arguments, reading) && (place.git)(&start, root);
    }
    SET.iter()
        .find(|vetted| vetted.program == program)
        .is_some_and(|vetted| {
            let reading = Reading {
                no_directories: vetted.no_directories,
                revisions: false,
            };
            vetted.qualifies(arguments) && reach::within(place, root, dir, arguments, reading)
        })
}

/// Whether a file beside the command would be run in place of `program`:
/// `cmd.exe` looks in the current directory before `PATH`.
fn shadowed(directories: &[&Path], program: &str) -> bool {
    const EXTENSIONS: &[&str] = &[
        "com", "exe", "bat", "cmd", "vbs", "vbe", "js", "jse", "wsf", "wsh", "msc", "ps1",
    ];
    directories.iter().any(|directory| {
        EXTENSIONS
            .iter()
            .any(|extension| directory.join(format!("{program}.{extension}")).exists())
    })
}

/// One vetted program, with the arguments that put it outside the set.
struct Vetted {
    program: &'static str,
    /// Option spellings refused at the front of an option token: `--output`,
    /// `--output=file`, `-exec`, `-execdir`.
    refuses: &'static [&'static str],
    /// Letters refused inside a clustered short option: `-of`, `-T`, `-C`.
    letters: &'static [char],
    /// Positional arguments beyond this many write a file of their own
    /// (`uniq in out`).
    positionals: usize,
    /// Option-and-value pairs refused together, for a value that changes what
    /// the program reads rather than what it prints (`grep -d recurse`).
    values: &'static [(&'static str, &'static str)],
    /// A directory argument makes it walk a tree, links in it included.
    no_directories: bool,
}

impl Vetted {
    const fn new(
        program: &'static str,
        refuses: &'static [&'static str],
        letters: &'static [char],
        positionals: usize,
    ) -> Self {
        Self {
            program,
            refuses,
            letters,
            positionals,
            values: &[],
            no_directories: false,
        }
    }

    /// Refuses the pairs given: an option and the one value of it that puts
    /// the program back in the question.
    const fn refusing_values(mut self, values: &'static [(&'static str, &'static str)]) -> Self {
        self.values = values;
        self
    }

    /// Refuses a directory argument.
    const fn refusing_directories(mut self) -> Self {
        self.no_directories = true;
        self
    }

    /// A program whose every argument only describes what to print.
    const fn plain(program: &'static str) -> Self {
        Self::new(program, &[], &[], usize::MAX)
    }

    fn qualifies(&self, arguments: &[String]) -> bool {
        let mut positionals = 0;
        for (index, argument) in arguments.iter().enumerate() {
            if self
                .values
                .iter()
                .any(|(option, value)| argument == option && follows(arguments, index, value))
            {
                return false;
            }
            if argument.len() > 1 && argument.starts_with('-') {
                if self
                    .refuses
                    .iter()
                    .any(|spelling| states(argument, spelling))
                {
                    return false;
                }
                let cluster = &argument[1..];
                if !argument.starts_with("--")
                    && self.letters.iter().any(|letter| cluster.contains(*letter))
                {
                    return false;
                }
            } else {
                positionals += 1;
                if positionals > self.positionals {
                    return false;
                }
            }
        }
        true
    }
}

/// Whether the argument after `index` is `value`.
fn follows(arguments: &[String], index: usize, value: &str) -> bool {
    arguments.get(index + 1).is_some_and(|next| next == value)
}

/// Whether the option token states the refused spelling: itself, anything it
/// begins, or — for a long option — a shortening of it, which GNU programs and
/// `git` accept.
fn states(argument: &str, spelling: &str) -> bool {
    if argument.starts_with(spelling) {
        return true;
    }
    let name = argument.split('=').next().unwrap_or(argument);
    // `--text` is an option of its own, not a shortened `--textconv`.
    name.len() > 2 && name.starts_with("--") && name != "--text" && spelling.starts_with(name)
}
