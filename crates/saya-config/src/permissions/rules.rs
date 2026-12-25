//! Command-prefix permission rules: the one matcher every surface reads.
//!
//! A rule is a command *prefix*, matched token by token: `cargo test` matches
//! `cargo test -p x` and never `cargo testx`. The matcher is deliberately
//! conservative on the allow side and unconditional on the deny side:
//!
//! - A command is split into segments on `&&`, `||`, `;`, `|`, `|&`, a
//!   single `&`, a newline, and a carriage return. Every segment must match
//!   an allow rule before a call is auto-allowed, and an empty segment (a
//!   trailing separator, a backgrounded command) matches nothing.
//! - A command that contains command substitution (`$(`, backticks), process
//!   substitution (`<(`/`>(`), or a heredoc (`<<`) is never auto-allowed: the
//!   prefix the operator read is not the whole command that runs. A command
//!   with unbalanced quotes is equally unreadable and is never auto-allowed.
//! - Output redirection is not part of the prefix a rule states, except a
//!   redirect to `/dev/null` and an fd duplication (`2>&1`, `>&2`). Input
//!   redirection from a file stays covered.
//! - A deny rule is evaluated first and applies in every mode. It is the one
//!   statement the rules cannot widen, and it reads the program a command
//!   really runs: a path by its basename, a `command`/`builtin`/`exec` prefix,
//!   an `env` with any options, the launchers that run a later program
//!   (`timeout`, `nice`, `nohup`, `stdbuf`, `time`, `xargs`, `find -exec`), and
//!   a script a shell runs with `-c` or `eval`, bounded in depth. A command it
//!   cannot read, mentioning a denied program, is refused rather than allowed.
//! - A leading `cd <dir> &&` (a directory inside the workspace, or a relative
//!   one with no `..`, `$`, or `~`) is stripped for matching only. On the deny
//!   side, and only there, the shapes a program can hide behind are stripped
//!   too: leading `NAME=value` assignments, wrappers, and the openers of a
//!   subshell or a command substitution (`(`, `$(`, a backtick) on the program
//!   token itself. On the allow side an assignment or `env` makes the segment
//!   match nothing, because it can change what the program does.
//! - The vetted read-only set ([`read_only`]) is a third answer, narrower than
//!   an allow rule: a command whose every part only reads earns
//!   [`CommandDecision::ReadOnly`], and the asking modes skip their question
//!   for it. A deny rule still refuses first, and
//!   [`ReadOnlySet::Off`] withholds the answer whole.
//!
//! The rules are trusted-layer configuration. A project `.saya/config.toml`
//! cannot state them, and a violation of the bounds below is a diagnostic —
//! never a panic and never a silently widened rule.

use std::{fmt, path::Path};

mod cd;
mod cover;
mod filters;
mod guards;
mod launch;
mod plumbing;
mod read_only;
mod reading;
mod resolve;
mod scan;
mod words;

pub use read_only::ReadOnlySet;
pub use read_only::ShellPlace;
pub use read_only::named_paths;
pub use read_only::why_asks;

pub(crate) use guards::{PROGRAM_ONLY, is_guarded, script_inside};
pub(crate) use plumbing::is_output_filter;
pub(crate) use reading::{read, words};
pub(crate) use scan::Sep;

use cd::strip_leading_cd;
use resolve::mentions_program;
use scan::{scan, tokens};

/// At most this many rules per list (`allow`, `deny`).
pub const MAX_COMMAND_RULES: usize = 64;

/// At most this many bytes in one rule.
pub const MAX_COMMAND_RULE_BYTES: usize = 256;

/// A parsed command prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRule {
    text: String,
    tokens: Vec<String>,
    /// Saved through the always-allow offer rather than stated by the user:
    /// only these rules are held to the guards (see [`guards`]).
    saved: bool,
}

impl CommandRule {
    /// Parses one stated rule, refusing the shapes that cannot be matched
    /// exactly: empty, over the byte ceiling, or carrying a control character.
    pub fn parse(raw: &str) -> Result<Self, RuleError> {
        if raw.trim().is_empty() {
            return Err(RuleError::Empty);
        }
        if raw.len() > MAX_COMMAND_RULE_BYTES {
            return Err(RuleError::TooLong {
                bytes: raw.len(),
                max: MAX_COMMAND_RULE_BYTES,
            });
        }
        if raw.chars().any(char::is_control) {
            return Err(RuleError::ControlCharacter);
        }
        let tokens = tokens(raw);
        if tokens.is_empty() {
            return Err(RuleError::Empty);
        }
        Ok(Self {
            text: raw.to_owned(),
            tokens,
            saved: false,
        })
    }

    /// A rule saved through the always-allow offer. It matches exactly like a
    /// stated one, but the guarded forms (`find -delete`, a `git config`
    /// write, a script outside the workspace) still ask under it.
    pub fn parse_saved(raw: &str) -> Result<Self, RuleError> {
        Self::parse(raw).map(|rule| Self {
            saved: true,
            ..rule
        })
    }

    /// The rule exactly as the operator stated it, for a refusal that names
    /// what matched.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The program a rule names — its first token — for the fail-closed reading
    /// of a command whose script the deny side could not read.
    fn program(&self) -> &str {
        self.tokens.first().map(String::as_str).unwrap_or_default()
    }

    fn matches(&self, segment: &[String]) -> bool {
        segment.len() >= self.tokens.len()
            && self
                .tokens
                .iter()
                .zip(segment)
                .all(|(rule, token)| rule == token)
    }

    /// Deny matching, which additionally names a program by the basename of the
    /// path it arrives as: `/bin/rm -rf x` and `./rm` are denied by `rm`.
    /// `\rm` stays a different prefix — the rule is a prefix, not a sandbox.
    fn matches_deny(&self, segment: &[String]) -> bool {
        let Some((first, rest)) = segment.split_first() else {
            return false;
        };
        let Some((rule_first, rule_rest)) = self.tokens.split_first() else {
            return false;
        };
        let first_matches = rule_first == first || resolve::names_by_path(first, rule_first);
        first_matches
            && rest.len() >= rule_rest.len()
            && rule_rest
                .iter()
                .zip(rest)
                .all(|(rule, token)| rule == token)
    }
}

/// Why a rule could not be parsed. Rendered into the config diagnostic; never
/// a panic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleError {
    Empty,
    TooLong { bytes: usize, max: usize },
    ControlCharacter,
}

impl fmt::Display for RuleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(formatter, "the rule is empty"),
            Self::TooLong { bytes, max } => {
                write!(formatter, "the rule is {bytes} bytes; the ceiling is {max}")
            }
            Self::ControlCharacter => write!(formatter, "the rule contains a control character"),
        }
    }
}

/// The resolved rules. `diagnostics` carries every stated rule that was
/// refused, so a typo is reported rather than silently inert.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandRules {
    pub allow: Vec<CommandRule>,
    pub deny: Vec<CommandRule>,
    pub diagnostics: Vec<String>,
    /// Whether the vetted read-only set may answer a command. On by default,
    /// and the one switch a cautious user turns off
    /// (`[permissions] read_only_commands = false`).
    pub read_only_set: ReadOnlySet,
}

/// What one command earns under the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandDecision<'a> {
    /// A deny rule matched; the call is refused in every mode.
    Deny(&'a CommandRule),
    /// Every segment matched an allow rule, and the command carries no
    /// substitution or heredoc.
    Allow,
    /// Every segment is a vetted read-only command ([`read_only`]), and the
    /// command carries no substitution, heredoc, or unsafe redirect: the asking
    /// modes run it without a question.
    ReadOnly,
    /// Nothing matched; today's lane decision applies unchanged.
    Unmatched,
}

/// The one matcher, for a caller that cannot look at the repository: a vetted
/// `git` is asked. `workspace` is the shell's workspace root, when one is
/// known; it bounds the leading `cd` the allow side may strip.
pub fn decide<'a>(
    rules: &'a CommandRules,
    command: &str,
    workspace: Option<&Path>,
) -> CommandDecision<'a> {
    decide_at(rules, command, &ShellPlace::new(workspace))
}

/// The matcher for a command about to run in `place`.
pub fn decide_at<'a>(
    rules: &'a CommandRules,
    command: &str,
    place: &ShellPlace<'_>,
) -> CommandDecision<'a> {
    let workspace = place.root;
    let mut scan = scan(command);
    // The directory a leading `cd` states is part of where the command reads:
    // a vetted `git` is decided over the repository it would reach.
    let cd = strip_leading_cd(&mut scan, workspace);
    // The two sides read the segment differently. Deny resolves the program a
    // command really runs (wrappers, options, assignments, a shell's script);
    // allow reads the tokens as written, because an assignment or a wrapper can
    // change what the program does, so it is not covered by the prefix the
    // operator stated.
    let segments = &scan.segments;
    let raw: Vec<Vec<String>> = segments.iter().map(|segment| tokens(segment)).collect();
    let deny = resolve::read(segments);
    // Deny first, and regardless of substitution or readability: the refusal
    // does not depend on the allow side being parseable.
    for rule in &rules.deny {
        if deny
            .segments
            .iter()
            .any(|segment| rule.matches_deny(segment))
        {
            return CommandDecision::Deny(rule);
        }
    }
    // Fail closed: where a script was past the recursion bound, or could not be
    // read, a command that mentions a denied program anywhere is refused —
    // never allowed because the deny side ran out of ways to look.
    if deny.undecided {
        for rule in &rules.deny {
            if mentions_program(command, rule.program()) {
                return CommandDecision::Deny(rule);
            }
        }
    }
    if scan.substitution || scan.unbalanced || scan.unsafe_redirect || scan.unknown {
        return CommandDecision::Unmatched;
    }
    // An empty segment (a trailing separator, a backgrounded command) matches
    // no rule, so it is not covered. Nothing is filtered: dropping it would
    // silently widen the command.
    let stripped = cd.as_ref().map(|(dir, _)| dir.as_str());
    if cover::covers(rules, &scan, &raw, workspace, stripped) {
        return CommandDecision::Allow;
    }
    // A command whose every part only reads is the built-in answer, after the
    // operator's own: it skips a question, and never widens a mode.
    if rules.read_only_set.permits() && read_only::qualifies(&scan, place, cd.as_ref()) {
        return CommandDecision::ReadOnly;
    }
    CommandDecision::Unmatched
}

#[cfg(test)]
#[path = "read_only_cases.rs"]
mod read_only_cases;

#[cfg(test)]
#[path = "read_only_fixture.rs"]
mod read_only_fixture;

#[cfg(test)]
#[path = "read_only_reach_tests.rs"]
mod read_only_reach_tests;

#[cfg(all(test, unix))]
#[path = "read_only_redirect_tests.rs"]
mod read_only_redirect_tests;

#[cfg(test)]
#[path = "read_only_tests.rs"]
mod read_only_tests;

#[cfg(test)]
#[path = "read_only_why_tests.rs"]
mod read_only_why_tests;

#[cfg(test)]
#[path = "rules_deny_tests.rs"]
mod rules_deny_tests;

#[cfg(test)]
#[path = "rules_tests.rs"]
mod rules_tests;

#[cfg(test)]
#[path = "rules_wrapper_tests.rs"]
mod rules_wrapper_tests;
