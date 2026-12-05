//! The prefix one command segment would state as a saved rule.

use std::path::Path;

use super::super::rules::{PROGRAM_ONLY, is_guarded, script_inside, words};

use super::destructive::is_destructive;
use super::grammar::AlwaysRefusal;
use super::programs::{LAUNCHERS, interpreter_prefix, is_interpreter};

/// The prefix for `text`, one segment already split from its command: the
/// program alone when its first argument is a flag, the program and its first
/// plain argument otherwise.
pub(super) fn prefix_of(
    text: &str,
    workspace: Option<&Path>,
    cd: Option<&str>,
) -> Result<String, AlwaysRefusal> {
    use AlwaysRefusal as R;
    let list: Vec<&str> = text.split_whitespace().collect();
    let Some(&program) = list.first() else {
        return Err(R::Compound);
    };
    if program.contains('=') {
        return Err(R::EnvAssignment);
    }
    if program.contains(['*', '?', '[', ']']) {
        return Err(R::Glob);
    }
    let folded = program.to_ascii_lowercase();
    let folded = folded.strip_suffix(".exe").unwrap_or(&folded);
    let argument = list.get(1).copied().unwrap_or_default();
    if program.contains(['/', '\\']) {
        if !workspace_script(program, workspace, cd) {
            return Err(R::PathProgram);
        }
    } else {
        if LAUNCHERS.contains(&folded) {
            return Err(R::Launcher);
        }
        if is_interpreter(folded) {
            let prefix = interpreter_prefix(folded, &list)?;
            return plain(prefix);
        }
        if is_destructive(folded, argument) {
            return Err(R::Destructive);
        }
    }
    if is_guarded(&words(text)) {
        return Err(R::Guarded);
    }
    let prefix = if PROGRAM_ONLY.contains(&folded) || list.len() == 1 {
        if folded == "git" {
            return Err(R::ProgramOnly);
        }
        program.to_owned()
    } else if argument.starts_with('-') {
        if folded == "git" {
            return Err(R::FlagAfterProgram);
        }
        program.to_owned()
    } else if argument.starts_with('+') && folded == "cargo" {
        let Some(next) = list.get(2).filter(|next| !next.starts_with('-')) else {
            return Err(R::FlagAfterProgram);
        };
        if is_destructive(folded, next) {
            return Err(R::Destructive);
        }
        format!("{program} {argument} {next}")
    } else {
        format!("{program} {argument}")
    };
    plain(prefix)
}

/// A prefix is stated only in words made of plain characters.
fn plain(prefix: String) -> Result<String, AlwaysRefusal> {
    if prefix.split(' ').all(is_plain_word) {
        Ok(prefix)
    } else {
        Err(AlwaysRefusal::NotPlain)
    }
}

/// Letters, digits and the punctuation a program, subcommand or relative
/// script name is made of: never a quote, expansion, glob, brace, escape or a
/// traversal.
pub(super) fn is_plain_word(word: &str) -> bool {
    !word.is_empty()
        && !word.split('/').any(|part| part == "..")
        && word.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '-' | '_' | '.' | '/' | ':' | '=' | '+' | '@' | ',')
        })
}

/// A program written as a path is offered only as a relative script that
/// exists inside the workspace (read from the directory a leading `cd` named):
/// no absolute path, no drive, no backslash, no `..`, no link out.
fn workspace_script(program: &str, workspace: Option<&Path>, cd: Option<&str>) -> bool {
    let path = Path::new(program);
    let drive = program.as_bytes().get(1) == Some(&b':');
    if program.contains('\\') || drive || path.has_root() || path.is_absolute() {
        return false;
    }
    if !is_plain_word(program) || program.ends_with('/') || !script_inside(program, workspace, cd) {
        return false;
    }
    workspace.is_none_or(|root| {
        cd.map_or_else(|| root.to_path_buf(), |dir| root.join(dir))
            .join(path)
            .is_file()
    })
}
