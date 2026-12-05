//! The one table of guarded families: programs a saved rule may name, whose
//! dangerous forms still ask whatever the rule says.
//!
//! A guard is read at match time, over every allowed segment, so a rule that
//! was saved for the harmless form can never run the dangerous one. The offer
//! reads the same table: a command that is itself guarded is not offered a
//! rule, because the rule would not pre-answer it.

use std::path::{Component, Path};

/// Programs offered as the bare program, never program plus first argument:
/// their first argument is a path, not a subcommand.
pub(crate) const PROGRAM_ONLY: &[&str] = &["find"];

/// `find` actions that run a program, delete, or write a file.
const FIND_ASKS: &[&str] = &["-exec", "-execdir", "-ok", "-okdir", "-delete", "-fls"];
/// `find` actions that write a file (`-fprint`, `-fprint0`, `-fprintf`).
const FIND_ASKS_PREFIX: &str = "-fprint";

/// `git config` flags that read: a segment carrying one never writes.
const GIT_CONFIG_READS: &[&str] = &[
    "--get",
    "--get-all",
    "--get-regexp",
    "--get-urlmatch",
    "--list",
    "-l",
];
/// `git config` flags that write or open an editor.
const GIT_CONFIG_WRITES: &[&str] = &[
    "--add",
    "--unset",
    "--unset-all",
    "--replace-all",
    "--edit",
    "-e",
    "--rename-section",
    "--remove-section",
    "--file",
    "-f",
];

/// Whether the segment (its tokens, quotes already removed) is a form that
/// asks even under an allow rule for its program.
pub(crate) fn is_guarded(tokens: &[String]) -> bool {
    let Some(program) = tokens.first().map(|token| program_name(token)) else {
        return false;
    };
    match program.as_str() {
        "find" => tokens[1..]
            .iter()
            .any(|arg| FIND_ASKS.contains(&arg.as_str()) || arg.starts_with(FIND_ASKS_PREFIX)),
        "git" => {
            tokens.get(1).is_some_and(|sub| sub == "config") && git_config_writes(&tokens[2..])
        }
        _ => false,
    }
}

/// `git config key value` sets, `git config key` reads: with no reading flag,
/// two operands or any writing flag is a write.
fn git_config_writes(args: &[String]) -> bool {
    if args
        .iter()
        .any(|arg| GIT_CONFIG_WRITES.contains(&arg.as_str()))
    {
        return true;
    }
    if args
        .iter()
        .any(|arg| GIT_CONFIG_READS.contains(&arg.as_str()))
    {
        return false;
    }
    args.iter().filter(|arg| !arg.starts_with('-')).count() >= 2
}

fn program_name(token: &str) -> String {
    let name = Path::new(token)
        .file_name()
        .map_or(token, |name| name.to_str().unwrap_or(token))
        .to_ascii_lowercase();
    name.strip_suffix(".exe")
        .map_or(name.clone(), str::to_owned)
}

/// Whether a relative-path program (`./gradlew`, `scripts/x.sh`) still
/// resolves inside the workspace. A bare name and an absolute path are not
/// this table's to judge. `cd` is the directory a stripped leading `cd` named.
pub(crate) fn script_inside(program: &str, workspace: Option<&Path>, cd: Option<&str>) -> bool {
    let path = Path::new(program);
    if !program.contains('/') || path.has_root() || path.is_absolute() {
        return true;
    }
    if path
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return false;
    }
    let Some(root) = workspace else {
        return true;
    };
    let base = cd.map_or_else(|| root.to_path_buf(), |dir| root.join(dir));
    let (Ok(resolved), Ok(root)) = (base.join(path).canonicalize(), root.canonicalize()) else {
        return false;
    };
    resolved.starts_with(root)
}
