//! What the scanner can say it has read: the characters it knows the meaning
//! of, and the two redirects that write nothing. Anything else is asked.

use std::iter::Peekable;
use std::str::Chars;

/// Whether an unquoted character is one the reading follows. `starts_word`
/// matters for `=`, which `zsh` expands to a program's path.
pub(super) fn character(c: char, starts_word: bool, cmd: bool) -> bool {
    // `cmd.exe` escapes with `^` and expands `!`.
    if cmd && matches!(c, '^' | '!') {
        return false;
    }
    match c {
        '=' => !starts_word,
        ' ' | '\t' | '\n' | '\'' | '"' | '\\' | '#' | ';' | '&' | '|' | '<' | '>' => true,
        // Each of these sets its own flag.
        '$' | '~' | '`' | '*' | '?' | '[' => true,
        '.' | ',' | '-' | '_' | '/' | ':' | '+' | '@' | '%' | '^' | '!' | '{' | '}' | ']' => true,
        c => c.is_alphanumeric(),
    }
}

/// Consumes the target of an output redirect when it writes nothing: exactly
/// the null device, or `&` with a descriptor number or `-`, each ending the
/// word. Otherwise the text is left where it is.
pub(super) fn harmless_target(chars: &mut Peekable<Chars<'_>>, appending: bool, cmd: bool) -> bool {
    let mut ahead = chars.clone();
    if ahead.next_if_eq(&'&').is_some() {
        // `>>&` sends both streams to a file in `zsh`.
        if appending {
            return false;
        }
        if ahead.next_if_eq(&'-').is_none() {
            let mut digits = 0;
            while ahead.next_if(char::is_ascii_digit).is_some() {
                digits += 1;
            }
            if digits == 0 {
                return false;
            }
        }
    } else {
        while ahead.next_if(|c| matches!(c, ' ' | '\t')).is_some() {}
        let mut word = String::new();
        while let Some(next) = ahead.next_if(|c| !ends_word(*c)) {
            word.push(next);
        }
        let null = word == "/dev/null" || (cmd && word.eq_ignore_ascii_case("nul"));
        if !null {
            return false;
        }
    }
    if ahead.peek().is_some_and(|next| !ends_word(*next)) {
        return false;
    }
    *chars = ahead;
    true
}

/// Where a shell ends a word. A carriage return is not one of these.
fn ends_word(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | ';' | '|' | '&' | '<' | '>' | ')')
}
