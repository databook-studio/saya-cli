//! The "always allow" grammar: which approved commands may be offered as a
//! saved rule, and the exact prefixes the rule would state.
//!
//! A saved rule is a consent that outlives the session, so the offer is
//! narrower than the matcher's own allow rules, and it is built from the
//! matcher's own reading of the command ([`read`]) so the offer and the match
//! cannot disagree about where one command ends:
//!
//! - A command is one or more segments joined by `&&`, `;`, `||` or a
//!   leading `cd <dir inside the workspace> &&`; each segment that no rule
//!   already allows is offered one prefix, at most [`MAX_COMMANDS`] in all. If
//!   any segment cannot be offered, none is.
//! - A pipe into a pure output filter, and `2>&1`, `>&2`, `>/dev/null`, are
//!   plumbing: the offer is made for the main command. Any other redirect,
//!   pipe target, heredoc or substitution refuses the offer.
//! - A segment's prefix is its program alone when the first argument is a
//!   flag (or the program is `find`), its program and first plain argument
//!   otherwise, `cargo +toolchain sub` for a toolchain, and the named form for
//!   an interpreter (`python -m mod`, `bun run script`, `node --test`).
//!   `git` needs a plain subcommand, since a flag can hide `push`.
//! - A workspace-relative script (`./gradlew build`) keeps its path.
//! - Shells, launchers, bare interpreters, the destructive table and the
//!   guarded forms ([`super::super::rules::is_guarded`]) are refused, each
//!   with its own [`AlwaysRefusal`]. A deny rule keeps the offer from being
//!   made at all.
//!
//! Every offer is then re-run through the matcher: a prefix set that would not
//! let the very command through is never offered.

use std::path::Path;

use super::segment::prefix_of;

use super::super::rules::{Sep, is_output_filter, read};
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
    /// A pipe into a program that is not a pure output filter.
    PipeTarget,
    /// More commands than one offer covers.
    TooManyCommands,
    /// A form that asks whatever rule is saved (`find -delete`).
    Guarded,
    /// Every command in it is already allowed by a rule.
    AlreadyAllowed,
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
            Self::PipeTarget => "it pipes into a program that is not an output filter",
            Self::TooManyCommands => "it chains more commands than one rule offer covers",
            Self::Guarded => "this form always asks, whatever rule is saved",
            Self::AlreadyAllowed => "an existing rule already allows it",
        }
    }
}

/// The most commands one offer covers. Plumbing does not count.
pub const MAX_COMMANDS: usize = 4;

/// The prefixes a saved rule for `command` would state, one per command that
/// needs one. `rules` supplies the deny rules the offer must not cross and the
/// allow rules that already cover a segment; `workspace` is the root the
/// matcher reads a leading `cd` and a relative script against.
pub fn always_allow_prefixes(
    command: &str,
    rules: &CommandRules,
    workspace: Option<&Path>,
) -> Result<Vec<String>, AlwaysRefusal> {
    use AlwaysRefusal as R;
    if command.trim().is_empty() {
        return Err(R::Empty);
    }
    if command.len() > MAX_COMMAND_RULE_BYTES {
        return Err(R::TooLong);
    }
    if command.contains("<<") {
        return Err(R::Heredoc);
    }
    if command.contains(['`']) || ["$(", "<(", ">("].iter().any(|s| command.contains(s)) {
        return Err(R::Substitution);
    }
    if command.contains('<') {
        return Err(R::Redirection);
    }
    let reading = read(command, workspace);
    if reading.unbalanced {
        return Err(R::NotPlain);
    }
    if reading.unsafe_redirect {
        return Err(R::Redirection);
    }
    if reading
        .seps
        .iter()
        .any(|sep| matches!(sep, Sep::Background | Sep::Line))
    {
        return Err(R::Compound);
    }
    let allowed = CommandRules {
        allow: rules.allow.clone(),
        ..Default::default()
    };
    let mut prefixes: Vec<String> = Vec::new();
    let mut commands = 0;
    for (index, text) in reading.segments.iter().enumerate() {
        if index > 0 && reading.seps[index - 1] == Sep::Pipe {
            if is_output_filter(text) {
                continue;
            }
            return Err(R::PipeTarget);
        }
        commands += 1;
        if commands > MAX_COMMANDS {
            return Err(R::TooManyCommands);
        }
        let prefix = prefix_of(text, workspace, reading.cd.as_deref())?;
        if decide(&allowed, text, workspace) != CommandDecision::Allow
            && !prefixes.contains(&prefix)
        {
            prefixes.push(prefix);
        }
    }
    if prefixes.is_empty() {
        return Err(R::AlreadyAllowed);
    }
    for prefix in &prefixes {
        denied_nowhere(rules, command, prefix, workspace)?;
    }
    let mut probe = allowed;
    for prefix in &prefixes {
        probe
            .allow
            .push(CommandRule::parse_saved(prefix).map_err(|_| R::NotPlain)?);
    }
    if decide(&probe, command, workspace) != CommandDecision::Allow {
        return Err(R::NotPlain);
    }
    Ok(prefixes)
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

/// Whether a stored prefix is still one this grammar would have offered, as
/// itself and alone: the check a loaded rule passes before it is trusted.
pub fn is_offerable_prefix(prefix: &str) -> bool {
    always_allow_prefixes(prefix, &CommandRules::default(), None)
        .is_ok_and(|offered| offered == [prefix])
}
