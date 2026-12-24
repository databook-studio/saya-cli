//! The catalogue: the programs the read-only set vets, and the arguments that
//! put each of them back into the question.
//!
//! A program's own configuration can make it run something the command line
//! never names — a repository's `git` can name a diff filter, a pager, or an
//! external program — so only `git` spellings that cannot page, exec, or write
//! are vetted here, and every other program is listed with the arguments that
//! would take it out of the set.

use super::{Vetted, states};

/// `git`'s subcommand decides, so it is read separately from [`SET`].
pub(super) const GIT: &str = "git";

/// The global options `git` may be given before its subcommand: the directory
/// it changes to is taken with its value, and the rest only remove work.
const GIT_GLOBALS: &[&str] = &[
    "--no-pager",
    "--no-optional-locks",
    "--no-replace-objects",
    "--literal-pathspecs",
];

/// The spellings no vetted `git` subcommand may carry: they run another
/// program (`--ext-diff`, `--textconv`, a pager), write a file (`--output`),
/// or point `git` at one (`--exec-path`, `--config-env`).
const GIT_REFUSES: &[&str] = &[
    "--ext-diff",
    "--textconv",
    "--output",
    "--open-files-in-pager",
    "--exec-path",
    "--config-env",
    "--paginate",
    // Compares two paths as files, inside a repository or not.
    "--no-index",
    // Runs `git` again inside a nested repository, under its configuration.
    "--submodule",
];

/// Whether a `git` command only reads: a vetted subcommand, and no argument
/// that would run a program or write a file.
pub(super) fn git_qualifies(arguments: &[String]) -> bool {
    let mut index = 0;
    while let Some(token) = arguments.get(index) {
        if !token.starts_with('-') {
            break;
        }
        // `-C <dir>` changes where `git` reads, and changes nothing else. A
        // missing directory is not a subcommand, so the read stops here.
        if token == "-C" {
            index += 2;
            continue;
        }
        if !GIT_GLOBALS.contains(&token.as_str()) {
            return false;
        }
        index += 1;
    }
    let Some(subcommand) = arguments.get(index) else {
        return false;
    };
    let rest = &arguments[index + 1..];
    if rest.iter().any(|argument| {
        GIT_REFUSES
            .iter()
            .any(|spelling| states(argument, spelling))
    }) {
        return false;
    }
    match subcommand.as_str() {
        "status" | "log" | "diff" | "show" | "rev-parse" | "ls-files" | "blame" => true,
        "branch" => branch_qualifies(rest),
        // `remote` reads only as a listing, which is what `-v` asks for: the
        // subcommands that add, rename, or remove a remote are not vetted.
        "remote" => {
            !rest.is_empty()
                && rest
                    .iter()
                    .all(|argument| argument == "-v" || argument == "--verbose")
        }
        _ => false,
    }
}

/// The `-C <dir>` values in order: each is read from the one before, and `git`
/// reads the repository it ends in.
pub(super) fn git_dirs(arguments: &[String]) -> Vec<&str> {
    let mut dirs = Vec::new();
    let mut index = 0;
    while let Some(token) = arguments.get(index) {
        if token == "-C" {
            dirs.extend(arguments.get(index + 1).map(String::as_str));
            index += 2;
            continue;
        }
        if !token.starts_with('-') {
            break;
        }
        index += 1;
    }
    dirs
}

/// `git branch` reads only as a listing: no arguments, a listing flag, or a
/// pattern after `--list`. A bare word names a branch to create or delete.
fn branch_qualifies(arguments: &[String]) -> bool {
    let mut listing = false;
    for argument in arguments {
        match argument.as_str() {
            "-a" | "--all" | "-r" | "--remotes" => {}
            "--list" => listing = true,
            _ if argument.starts_with('-') => return false,
            _ if listing => {}
            _ => return false,
        }
    }
    true
}

/// The vetted programs. Every entry names the arguments that would take it out
/// of the set, so a new program arrives with its own read-only argument check.
pub(super) const SET: &[Vetted] = &[
    Vetted::plain("cat"),
    Vetted::plain("cut"),
    Vetted::plain("df"),
    // `diff` on a directory reads the files under it, links included, and `-l`
    // pipes through another program.
    Vetted::new(
        "diff",
        &["--recursive", "--paginate"],
        &['r', 'l'],
        usize::MAX,
    )
    .refusing_directories(),
    // `du -L`, `-H` and `-D` follow links; `--files0-from` reads a list of names.
    Vetted::new(
        "du",
        &["--dereference", "--files0-from"],
        &['L', 'H', 'D'],
        usize::MAX,
    ),
    Vetted::plain("echo"),
    // `grep -r` reads every file under a directory, hidden files included — the
    // `.env` a path rule would refuse — so a recursive grep keeps asking.
    Vetted::new(
        "grep",
        &[
            "--recursive",
            "--dereference-recursive",
            "--directories=recurse",
        ],
        &['r', 'R'],
        usize::MAX,
    )
    .refusing_values(&[("-d", "recurse")]),
    Vetted::plain("head"),
    // `ls -L` follows the links it lists.
    Vetted::new("ls", &["--dereference"], &['L'], usize::MAX),
    Vetted::plain("pwd"),
    Vetted::plain("stat"),
    Vetted::plain("type"),
    Vetted::new("wc", &["--files0-from"], &[], usize::MAX),
    Vetted::plain("which"),
    // `file -C` compiles a magic database into the user's tree, in a cluster
    // (`-bC`) as much as at the front of the token.
    // `-f` reads names from a file, and `-z` may run a decompressor.
    Vetted::new(
        "file",
        &["-C", "--compile", "--files-from", "--uncompress"],
        &['C', 'f', 'z', 'Z'],
        usize::MAX,
    ),
    // `tail --follow` never returns: the capture would wait on it.
    Vetted::new("tail", &["--follow"], &['f', 'F'], usize::MAX),
    // `sort -o`/`--output` writes the sorted file, and `-T` its temporaries.
    Vetted::new(
        "sort",
        &[
            "--output",
            "--compress-program",
            "--temporary-directory",
            "--random-source",
            "--files0-from",
        ],
        &['o', 'T'],
        usize::MAX,
    ),
    // `uniq in out` writes `out`.
    Vetted::new("uniq", &[], &[], 1),
    // `tree -o`/`--output` writes the tree to a file.
    Vetted::new("tree", &["--output"], &['o', 'l'], usize::MAX),
    // `find`'s actions run a program, delete a path, or write a file.
    Vetted::new(
        "find",
        &[
            "-exec",
            "-execdir",
            "-ok",
            "-okdir",
            "-delete",
            "-fprint",
            "-fprint0",
            "-fprintf",
            "-fls",
            "-follow",
            "-L",
            "-files0-from",
        ],
        &[],
        usize::MAX,
    ),
    // `rg --pre` runs a program over every file it reads; `--hidden`,
    // `-u`/`--unrestricted`, `--no-ignore*`, `-L`/`--follow`, and `-z`
    // each widen the walk to files a path rule refuses (hidden ones, ignored
    // ones, symlinked ones) or run a decompressor.
    Vetted::new(
        "rg",
        &[
            "--pre",
            "--pre-glob",
            "--pager",
            "--hidden",
            "--unrestricted",
            "--no-ignore",
            "--follow",
            "--search-zip",
            "-.",
            "--hostname-bin",
        ],
        &['u', 'L', 'z'],
        usize::MAX,
    ),
];
