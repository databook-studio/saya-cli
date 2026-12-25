//! The everyday-agent build: with the `databases` feature off, nothing the
//! command line shows names a database.
//!
//! The binary is the one a desktop app bundles, so its command tree, its help,
//! its slash catalogue and its usage errors are what a person reads. Each test
//! reads one of them and fails on a database command or a database word, naming
//! what it found.
#![cfg(not(feature = "databases"))]

#[path = "support/saya_command.rs"]
mod saya_command;

use clap::CommandFactory;
use saya_cli::{Cli, documented_commands, parse_slash_command};

/// Subcommands that only exist to work with a database.
const DATABASE_COMMANDS: [&str; 5] = ["connection", "query", "contracts", "investigation", "demo"];

/// Slash commands that only exist to work with a database.
const DATABASE_SLASH: [&str; 14] = [
    "connect",
    "connections",
    "include",
    "exclude",
    "schema",
    "sql",
    "export",
    "chart",
    "explain",
    "columns",
    "contracts",
    "investigation",
    "remember",
    "forget",
];

/// Words no help text of this build may carry.
const DATABASE_WORDS: [&str; 4] = ["database", "sql", "contract", "investigation"];

fn leaks(text: &str) -> Vec<&'static str> {
    let lower = text.to_lowercase();
    DATABASE_WORDS
        .into_iter()
        .filter(|word| lower.contains(word))
        .collect()
}

/// Every command in the tree, with the path that names it.
fn walk(command: &clap::Command, path: &str, out: &mut Vec<(String, clap::Command)>) {
    out.push((path.to_owned(), command.clone()));
    for sub in command.get_subcommands() {
        walk(sub, &format!("{path} {}", sub.get_name()), out);
    }
}

#[test]
fn the_command_tree_has_no_database_command() {
    let root = Cli::command();
    let names: Vec<&str> = root
        .get_subcommands()
        .map(clap::Command::get_name)
        .collect();
    assert!(!names.is_empty(), "the tree is read, not empty: {names:?}");
    for command in DATABASE_COMMANDS {
        assert!(
            !names.contains(&command),
            "`saya {command}` is in the no-database build: {names:?}"
        );
    }
}

#[test]
fn no_help_text_names_a_database() {
    let mut all = Vec::new();
    walk(&Cli::command(), "saya", &mut all);
    assert!(all.len() > 10, "the tree is walked: {} commands", all.len());
    let mut found = Vec::new();
    for (path, mut command) in all {
        let help = command.render_long_help().to_string();
        for word in leaks(&help) {
            found.push(format!("`{path}` help says `{word}`"));
        }
    }
    assert!(
        found.is_empty(),
        "database words in help:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_real_binary_prints_that_help() {
    let output = crate::saya_command::saya()
        .arg("--help")
        .env("HOME", std::env::temp_dir().join("saya-no-database"))
        .output()
        .expect("the binary runs");
    assert!(output.status.success(), "{output:?}");
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(help.contains("Usage:"), "{help}");
    assert_eq!(leaks(&help), Vec::<&str>::new(), "{help}");
}

#[test]
fn a_database_command_is_a_usage_error() {
    for command in DATABASE_COMMANDS {
        let output = crate::saya_command::saya()
            .arg(command)
            .env("HOME", std::env::temp_dir().join("saya-no-database"))
            .output()
            .expect("the binary runs");
        assert_eq!(
            output.status.code(),
            Some(2),
            "`saya {command}` is a usage error here: {output:?}"
        );
    }
}

#[test]
fn the_slash_catalogue_names_no_database_command() {
    let documented = documented_commands();
    assert!(
        documented.len() > 20,
        "the catalogue is read: {}",
        documented.len()
    );
    let mut found = Vec::new();
    for row in &documented {
        if DATABASE_SLASH.contains(&row.name) {
            found.push(format!("/{} is listed", row.name));
        }
        for alias in &row.aliases {
            if DATABASE_SLASH.contains(alias) {
                found.push(format!("/{alias} is listed as an alias of /{}", row.name));
            }
        }
        let text = format!("{} {} {}", row.name, row.args, row.description);
        for word in leaks(&text) {
            found.push(format!("/{} says `{word}`", row.name));
        }
    }
    assert!(
        found.is_empty(),
        "database commands in the catalogue:\n{}",
        found.join("\n")
    );
}

#[test]
fn a_database_slash_command_is_not_a_command() {
    for name in DATABASE_SLASH {
        let line = format!("/{name} x");
        assert!(
            !matches!(parse_slash_command(&line), Ok(Some(_))),
            "`{line}` parses as a command in the no-database build"
        );
    }
}
