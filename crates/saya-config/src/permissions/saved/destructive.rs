//! The one table of programs a saved rule is never offered for: their longer
//! forms can destroy, rewrite, or send data, and a two-word prefix cannot pin
//! which. Shells, interpreters and launchers (including `sudo`, `doas`, `su`,
//! `ssh`) are refused by their own, earlier, reasons in the grammar.

/// Programs that remove, move, overwrite or link files.
const FILES: &[&str] = &[
    "rm", "rmdir", "mv", "cp", "dd", "truncate", "shred", "ln", "install", "tee",
];
/// Programs that change permissions or ownership.
const OWNERSHIP: &[&str] = &["chmod", "chown", "chgrp"];
/// Programs that signal or end processes.
const PROCESS: &[&str] = &["kill", "pkill", "killall"];
/// Network clients that can send local data out or fetch and write remote data.
const NETWORK: &[&str] = &["curl", "wget", "nc", "ncat", "scp", "rsync", "ftp", "sftp"];
/// `git` subcommands that rewrite history or the working tree, or publish.
const GIT_REWRITE: &[&str] = &[
    "push",
    "reset",
    "clean",
    "checkout",
    "restore",
    "rebase",
    "filter-branch",
    "gc",
    "update-ref",
    "config",
];

/// Whether `program` (case-folded, without `.exe`) followed by `argument` is
/// in the table.
pub(super) fn is_destructive(program: &str, argument: &str) -> bool {
    [FILES, OWNERSHIP, PROCESS, NETWORK]
        .iter()
        .any(|family| family.contains(&program))
        || (program == "git" && GIT_REWRITE.contains(&argument.to_ascii_lowercase().as_str()))
}
