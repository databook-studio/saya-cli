//! Each shell's script generates, names every visible subcommand, and is
//! documented with an install line.

use super::script;
use crate::cli::Cli;
use clap::CommandFactory as _;
use clap_complete::Shell;

/// The shells the docs install lines cover.
const SHELLS: [(Shell, &str); 4] = [
    (Shell::Bash, "bash"),
    (Shell::Zsh, "zsh"),
    (Shell::Fish, "fish"),
    (Shell::PowerShell, "powershell"),
];

fn generate(shell: Shell) -> String {
    String::from_utf8(script(shell)).expect("a script is text")
}

#[test]
fn every_shell_script_names_the_visible_subcommands() {
    let names: Vec<String> = Cli::command()
        .get_subcommands()
        .filter(|command| !command.is_hide_set())
        .map(|command| command.get_name().to_owned())
        .collect();
    for required in ["start", "completions", "config"] {
        assert!(names.iter().any(|name| name == required), "{required}");
    }
    for (shell, label) in SHELLS {
        let text = generate(shell);
        assert!(!text.is_empty(), "{label}: the script is not empty");
        for name in &names {
            assert!(text.contains(name.as_str()), "{label}: names `{name}`");
        }
    }
}

#[test]
fn the_docs_give_an_install_line_for_each_shell() {
    let docs = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/reference/cli-setup.md"
    ))
    .expect("docs/reference/cli-setup.md reads");
    for (_, label) in SHELLS {
        assert!(
            docs.contains(&format!("saya completions --shell {label}")),
            "docs/reference/cli-setup.md installs {label} completions"
        );
    }
}
