//! Reading a shell command string: segmentation, tokens and substitutions.
//!
//! The scanner is deliberately textual. It expands nothing; it records the
//! facts that make a stated prefix untrue (a substitution, an unsafe redirect,
//! unbalanced quotes) and splits the command at the separators a shell would
//! honour.

mod understood;

/// A command split into segments, and the facts that make a prefix claim
/// untrue: a substitution, an unsafe output redirect, an expansion, or
/// unbalanced quotes.
pub(super) struct Scan {
    pub(super) segments: Vec<String>,
    /// What ended each segment but the last: `seps[i]` follows `segments[i]`.
    pub(super) seps: Vec<Sep>,
    pub(super) substitution: bool,
    pub(super) unsafe_redirect: bool,
    /// A `$` or `~` the shell would expand: what the command reads is then not
    /// the text that was read, so no vetted set may answer for it.
    pub(super) expansion: bool,
    /// An unquoted glob: the shell expands it to names the command never wrote,
    /// hidden and private ones included.
    pub(super) glob: bool,
    pub(super) unbalanced: bool,
    /// Something this reading does not follow: a control character, or an
    /// unquoted character with no known meaning.
    pub(super) unknown: bool,
}

/// The separator that ends a segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sep {
    /// `|` or `|&`: the next segment reads this one's output.
    Pipe,
    /// `&&`.
    And,
    /// `||`.
    Or,
    /// `;`.
    Semi,
    /// A lone `&`: the segment runs in the background.
    Background,
    /// A line break.
    Line,
}

pub(super) fn scan(command: &str) -> Scan {
    scan_as(command, cfg!(windows))
}

/// The reading for `cmd.exe` when `cmd` is true, else for a POSIX shell. It has
/// no `#` comment, and `^ % !` change what it runs. It has no `\` escape and no
/// `'` quote either: both are followed only where that cannot matter.
fn scan_as(command: &str, cmd: bool) -> Scan {
    let mut segments = Vec::new();
    let mut seps = Vec::new();
    let mut current = String::new();
    let mut chars = command.chars().peekable();
    let (mut single, mut double) = (false, false);
    let mut substitution = false;
    let mut unsafe_redirect = false;
    let mut expansion = false;
    let mut glob = false;
    // `cmd.exe` expands a `%name%` pair anywhere, quotes included.
    let mut unknown = cmd && command.matches('%').count() > 1;
    // Whether the next character starts a word, where `#` opens a comment.
    // `cmd.exe` has no `#` comment, so there it is read as text.
    let mut word_start = true;
    while let Some(c) = chars.next() {
        if c == '#' && word_start && !single && !double && !cmd {
            // The shell ignores the rest of the line, quotes included: read
            // as text, a quote in a comment would hide the lines after it.
            while chars.peek().is_some_and(|next| *next != '\n') {
                chars.next();
            }
            continue;
        }
        unknown |= c.is_control() && !matches!(c, '\n' | '\t');
        unknown |= !single && !double && !understood::character(c, word_start, cmd);
        // `cmd.exe` takes `'` as text, so it acts on what a `'` seems to hold.
        unknown |= cmd && single && cmd_acts_on(c);
        let started = word_start;
        word_start = !single
            && !double
            && matches!(
                c,
                ' ' | '\t' | '\n' | '\r' | ';' | '&' | '|' | '(' | '<' | '>'
            );
        match c {
            // `cmd.exe` acts on the character a `\` seems to escape.
            '\\' if !single && !(cmd && chars.peek().copied().is_some_and(cmd_acts_on)) => {
                match chars.peek().copied() {
                    // A backslash-newline joins the lines; it is not a separator.
                    Some('\n') => {
                        chars.next();
                        word_start = started;
                    }
                    Some('\r') => {
                        unknown = true;
                        chars.next();
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                    }
                    Some(next) => {
                        unknown |= next.is_control() && next != '\t';
                        current.push(c);
                        current.push(next);
                        chars.next();
                    }
                    None => current.push(c),
                }
            }
            '\'' if !double => {
                single = !single;
                current.push(c);
            }
            '"' if !single => {
                double = !double;
                current.push(c);
            }
            '`' if !single => {
                substitution = true;
                current.push(c);
            }
            '$' if !single => {
                current.push(c);
                // `$( )` runs a command; a bare `$NAME` expands to text the
                // command never stated, and both are past the set's reading.
                expansion = true;
                if chars.peek() == Some(&'(') {
                    substitution = true;
                    current.push(chars.next().expect("peeked"));
                }
            }
            '~' if !single => {
                // A tilde the shell expands names a home directory the command
                // never wrote out.
                expansion = true;
                current.push(c);
            }
            '*' | '?' | '[' if !single && !double => {
                // A glob outside every quote is expanded by the shell to the
                // names that match it, which the command never wrote.
                glob = true;
                current.push(c);
            }
            '<' if !single && !double => {
                current.push(c);
                if matches!(chars.peek(), Some('<') | Some('(')) {
                    substitution = true;
                }
                // `<>` creates the file it opens.
                unsafe_redirect |= chars.peek() == Some(&'>');
            }
            '>' if !single && !double => {
                // `&>` and `{fd}>` name their descriptor in ways not read here.
                let named = current.ends_with(['&', '}']);
                current.push(c);
                let second = chars.next_if(|next| matches!(next, '>' | '|'));
                current.extend(second);
                if named
                    || second == Some('|')
                    || !understood::harmless_target(&mut chars, second == Some('>'), cmd)
                {
                    unsafe_redirect = true;
                    // Kept, so `>&name` is not read as a background job.
                    current.extend(chars.next_if_eq(&'&'));
                }
            }
            '&' if !single && !double => match chars.peek() {
                Some('&') => {
                    chars.next();
                    segments.push(std::mem::take(&mut current));
                    seps.push(Sep::And);
                }
                // `&>` is a redirect form, not a background operator.
                Some('>') => current.push(c),
                _ => {
                    segments.push(std::mem::take(&mut current));
                    seps.push(Sep::Background);
                }
            },
            '|' if !single && !double => {
                let mut sep = Sep::Pipe;
                match chars.peek() {
                    Some('|') => {
                        chars.next();
                        sep = Sep::Or;
                    }
                    Some('&') => {
                        chars.next();
                    }
                    _ => {}
                }
                segments.push(std::mem::take(&mut current));
                seps.push(sep);
            }
            ';' | '\n' | '\r' if !single && !double => {
                // CRLF is one separator, not two.
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                segments.push(std::mem::take(&mut current));
                seps.push(if c == ';' { Sep::Semi } else { Sep::Line });
            }
            _ => current.push(c),
        }
    }
    segments.push(current);
    Scan {
        segments,
        seps,
        substitution,
        unsafe_redirect,
        expansion,
        glob,
        unbalanced: single || double,
        unknown,
    }
}

/// What `cmd.exe` acts on, whatever a `'` or `\` before it suggests.
fn cmd_acts_on(c: char) -> bool {
    matches!(c, '&' | '|' | '<' | '>' | '^' | '"' | '(' | ')')
}

/// Splits a segment into tokens. Whitespace separates; a matching pair of
/// surrounding quotes is removed from each token so `echo "x"` and
/// `echo x` match the same rule.
pub(super) fn tokens(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|token| {
            let token = token.trim_matches(|c| c == '\'' || c == '"');
            token.to_owned()
        })
        .collect()
}

#[cfg(test)]
#[path = "scan/tests.rs"]
mod tests;
