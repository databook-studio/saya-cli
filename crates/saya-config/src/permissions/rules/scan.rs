//! Reading a shell command string: segmentation, tokens and substitutions.
//!
//! The scanner is deliberately textual. It expands nothing; it records the
//! facts that make a stated prefix untrue (a substitution, an unsafe redirect,
//! unbalanced quotes) and splits the command at the separators a shell would
//! honour.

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
    let mut segments = Vec::new();
    let mut seps = Vec::new();
    let mut current = String::new();
    let mut chars = command.chars().peekable();
    let (mut single, mut double) = (false, false);
    let mut substitution = false;
    let mut unsafe_redirect = false;
    let mut expansion = false;
    let mut glob = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' if !single => match chars.peek().copied() {
                // A backslash-newline joins the lines; it is not a separator.
                Some('\n') => {
                    chars.next();
                }
                Some('\r') => {
                    chars.next();
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                }
                Some(next) => {
                    current.push(c);
                    current.push(next);
                    chars.next();
                }
                None => current.push(c),
            },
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
            }
            '>' if !single && !double => {
                current.push(c);
                if matches!(chars.peek(), Some('>') | Some('|')) {
                    current.push(chars.next().expect("peeked"));
                }
                unsafe_redirect |= !consume_redirect_target(&mut chars);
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
    }
}

/// Consumes the word after an output redirect and reports whether the allow
/// side may cover it: `/dev/null` (`NUL` on Windows) and an fd duplication (`>&2`) are safe,
/// every other target is not.
fn consume_redirect_target(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> bool {
    while matches!(chars.peek(), Some(' ') | Some('\t')) {
        chars.next();
    }
    if chars.peek() == Some(&'&') {
        let mut lookahead = chars.clone();
        lookahead.next();
        let digits: String = lookahead
            .by_ref()
            .take_while(char::is_ascii_digit)
            .collect();
        if digits.is_empty() {
            return false;
        }
        chars.next();
        for _ in 0..digits.len() {
            chars.next();
        }
        return true;
    }
    let mut word = String::new();
    while let Some(&next) = chars.peek() {
        if next.is_whitespace() || matches!(next, '&' | '|' | ';' | '<' | '>') {
            break;
        }
        word.push(chars.next().expect("peeked"));
    }
    let word = word.trim_matches(|c| c == '\'' || c == '"');
    word == "/dev/null" || (cfg!(windows) && word.eq_ignore_ascii_case("nul"))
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
