//! `saya completions --shell <shell>`: the script a shell sources to complete
//! `saya`'s subcommands and flags.

use crate::cli::Cli;
use clap::CommandFactory as _;
use clap_complete::Shell;

/// The completion script for `shell`.
///
/// Building the command tree and walking it in the shell generators recurses,
/// and the Windows main thread's stack reserve is 1 MiB — smaller than the
/// debug build's peak on every shell. Generate on a thread with a stack sized
/// for the tree, so the script is produced on every host.
pub(super) fn script(shell: Shell) -> Vec<u8> {
    std::thread::Builder::new()
        .name("completions".to_owned())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let mut cmd = Cli::command();
            let mut script = Vec::new();
            clap_complete::generate(shell, &mut cmd, "saya", &mut script);
            script
        })
        .expect("the completions thread starts")
        .join()
        .expect("the completions generator does not panic")
}

#[cfg(test)]
#[path = "completions_tests.rs"]
mod tests;
