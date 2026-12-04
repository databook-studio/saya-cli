//! The "always allow" grammar: which approved commands may be offered as a
//! saved rule, and the exact prefix the rule would state.
//!
//! The offer is deliberately narrower than the matcher's own allow rules. A
//! saved rule is a consent that outlives the session, so it is offered only
//! for a command that is one plain segment, whose first two words are a bare
//! program and a plain argument — the prefix the user read is then the prefix
//! that is stored, and the words that run are the words the rule names.
//! Everything else keeps asking every time. Each refusal has its own
//! [`AlwaysRefusal`] so a test (and a message) can say which construct stopped
//! the offer.
//!
//! Interpreters, shells and launchers are refused whole rather than by flag:
//! their meaning is in what they are handed, which a two-word prefix cannot
//! pin. A deny rule keeps the offer from being made at all.

use std::path::Path;

use super::destructive::is_destructive;

use super::super::{CommandDecision, CommandRule, CommandRules, MAX_COMMAND_RULE_BYTES, decide};

/// Why a command is not offered as a saved rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlwaysRefusal {
    /// The command is empty.
    Empty,
    /// The command is over the rule ceiling.
    TooLong,
    /// The command (or a word the prefix would state) is not plain text: a
    /// quote, escape, expansion, brace or control character, or one the
    /// matcher cannot read as a single segment.
    NotPlain,
    /// One word: the prefix would be the whole program, any argument.
    ProgramOnly,
    /// A leading `NAME=value` sets an environment the prefix does not name.
    EnvAssignment,
    /// A heredoc.
    Heredoc,
    /// A command, backtick or process substitution.
    Substitution,
    /// Any redirection.
    Redirection,
    /// A pipe, `&&`, `||`, `;`, `&` or a line break: more than one segment.
    Compound,
    /// A glob character in the program position.
    Glob,
    /// The program is a path rather than a bare name.
    PathProgram,
    /// A shell or script interpreter: its meaning is its input.
    Interpreter,
    /// A launcher that runs a later program, or a program that can.
    Launcher,
    /// The word after the program is a flag, so the prefix would state flags
    /// whose meaning the next word decides.
    FlagAfterProgram,
    /// A deny rule matches the command or the prefix.
    Denied,
    /// A program (or git subcommand) whose longer forms destroy or exfiltrate.
    Destructive,
}

impl AlwaysRefusal {
    /// The reason in words, for a refusal shown to the user.
    pub fn reason(self) -> &'static str {
        match self {
            Self::Empty => "the command is empty",
            Self::TooLong => "the command is too long to state as a rule",
            Self::NotPlain => "the command is not plain words",
            Self::ProgramOnly => "a rule needs a program and an argument",
            Self::EnvAssignment => "it starts with an environment assignment",
            Self::Heredoc => "it contains a heredoc",
            Self::Substitution => "it contains a substitution",
            Self::Redirection => "it contains a redirection",
            Self::Compound => "it is more than one command",
            Self::Glob => "the program name contains a glob",
            Self::PathProgram => "the program is a path, not a name",
            Self::Interpreter => "it runs a shell or interpreter",
            Self::Launcher => "it launches another program",
            Self::FlagAfterProgram => "a flag follows the program",
            Self::Denied => "a deny rule covers it",
            Self::Destructive => "its longer forms can destroy or send data",
        }
    }
}

/// The programs that read their meaning from what they are handed, or that run
/// a later program: refused whole.
const LAUNCHERS: &[&str] = &[
    "env", "sudo", "doas", "su", "xargs", "timeout", "nice", "nohup", "stdbuf", "time", "command",
    "builtin", "exec", "eval", "find", "watch", "parallel", "ssh", "setsid", "chroot", "unshare",
    "nsenter", "strace", "ltrace", "taskset", "ionice", "chrt", "flock", "busybox", "script",
];

const INTERPRETERS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "fish",
    "ksh",
    "csh",
    "tcsh",
    "ash",
    "pwsh",
    "powershell",
    "cmd",
    "ruby",
    "irb",
    "node",
    "nodejs",
    "perl",
    "php",
    "lua",
    "luajit",
    "deno",
    "bun",
    "tclsh",
    "osascript",
    "awk",
    "gawk",
    "mawk",
    "nawk",
    "jshell",
];

/// The prefix a saved rule for `command` would state: its first two words.
/// `rules` supplies the deny rules the offer must not cross; `workspace` is the
/// root the matcher reads a leading `cd` against.
pub fn always_allow_prefix(
    command: &str,
    rules: &CommandRules,
    workspace: Option<&Path>,
) -> Result<String, AlwaysRefusal> {
    use AlwaysRefusal as R;
    if command.trim().is_empty() {
        return Err(R::Empty);
    }
    if command.len() > MAX_COMMAND_RULE_BYTES {
        return Err(R::TooLong);
    }
    let first = command.split_whitespace().next().unwrap_or_default();
    if first.contains('=') {
        return Err(R::EnvAssignment);
    }
    if command.contains("<<") {
        return Err(R::Heredoc);
    }
    if command.contains(['`']) || ["$(", "<(", ">("].iter().any(|s| command.contains(s)) {
        return Err(R::Substitution);
    }
    if command.contains(['<', '>']) {
        return Err(R::Redirection);
    }
    if command.contains(['&', '|', ';', '\n', '\r']) {
        return Err(R::Compound);
    }
    if first.contains(['*', '?', '[', ']']) {
        return Err(R::Glob);
    }
    if first.contains(['/', '\\']) {
        return Err(R::PathProgram);
    }
    let whole = CommandRule::parse(command).map_err(|_| R::NotPlain)?;
    let probe = CommandRules {
        allow: vec![whole],
        ..Default::default()
    };
    if decide(&probe, command, workspace) != CommandDecision::Allow {
        return Err(R::NotPlain);
    }
    let mut words = command.split_whitespace();
    let program = words.next().unwrap_or_default();
    let folded = program.to_ascii_lowercase();
    let folded = folded.strip_suffix(".exe").unwrap_or(&folded);
    if LAUNCHERS.contains(&folded) {
        return Err(R::Launcher);
    }
    if INTERPRETERS.contains(&folded) || folded.starts_with("python") || folded.starts_with("pypy")
    {
        return Err(R::Interpreter);
    }
    let Some(argument) = words.next() else {
        return Err(R::ProgramOnly);
    };
    if argument.starts_with('-') {
        return Err(R::FlagAfterProgram);
    }
    if is_destructive(folded, argument) {
        return Err(R::Destructive);
    }
    if !is_plain_word(program) || !is_plain_word(argument) {
        return Err(R::NotPlain);
    }
    let prefix = format!("{program} {argument}");
    denied_nowhere(rules, command, &prefix, workspace)?;
    Ok(prefix)
}

/// Whether a deny rule would refuse the command or the stated prefix.
fn denied_nowhere(
    rules: &CommandRules,
    command: &str,
    prefix: &str,
    workspace: Option<&Path>,
) -> Result<(), AlwaysRefusal> {
    let deny_only = CommandRules {
        deny: rules.deny.clone(),
        ..Default::default()
    };
    for text in [command, prefix] {
        if matches!(
            decide(&deny_only, text, workspace),
            CommandDecision::Deny(_)
        ) {
            return Err(AlwaysRefusal::Denied);
        }
    }
    Ok(())
}

/// Letters, digits and the punctuation a program, subcommand or relative
/// script name is made of: never a quote, expansion, glob, brace, escape or a
/// traversal.
fn is_plain_word(word: &str) -> bool {
    !word.is_empty()
        && !word.split('/').any(|part| part == "..")
        && word.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '-' | '_' | '.' | '/' | ':' | '=' | '+' | '@' | ',')
        })
}

/// Whether a stored prefix is still one this grammar would have offered: the
/// check a loaded rule passes before it is trusted.
pub fn is_offerable_prefix(prefix: &str) -> bool {
    always_allow_prefix(prefix, &CommandRules::default(), None).as_deref() == Ok(prefix)
}
