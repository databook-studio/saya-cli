//! The one table of programs a saved rule is never offered for: their longer
//! forms can destroy, rewrite, or send data, and a two-word prefix cannot pin
//! which. Shells, interpreters and launchers (including `sudo`, `doas`, `su`,
//! `ssh`) are refused by their own, earlier, reasons in the grammar.

/// Programs that remove or irrecoverably overwrite files. Copy, move, link and
/// install are offered like any program: they change what a command names and
/// leave the rest to the approval that precedes every first run.
const FILES: &[&str] = &["rm", "rmdir", "dd", "truncate", "shred"];
/// Programs that change permissions or ownership.
const OWNERSHIP: &[&str] = &["chmod", "chown", "chgrp"];
/// Programs that signal or end processes.
const PROCESS: &[&str] = &["kill", "pkill", "killall"];
/// Network clients that can send local data out or fetch and write remote data.
const NETWORK: &[&str] = &["curl", "wget", "nc", "ncat", "scp", "rsync", "ftp", "sftp"];
/// `git` subcommands that rewrite history, discard untracked work, or publish.
const GIT_REWRITE: &[&str] = &[
    "push",
    "reset",
    "clean",
    "rebase",
    "filter-branch",
    "gc",
    "update-ref",
];

/// Whether `program` (case-folded, without `.exe`) followed by `argument` is
/// in the table.
pub(super) fn is_destructive(program: &str, argument: &str) -> bool {
    [FILES, OWNERSHIP, PROCESS, NETWORK]
        .iter()
        .any(|family| family.contains(&program))
        || (program == "git" && GIT_REWRITE.contains(&argument.to_ascii_lowercase().as_str()))
}
