//! Which line of a failed server's stderr is worth repeating. Some runtimes
//! end with the error, others with the bottom of a stack trace.

#[cfg(test)]
#[path = "last_words_tests.rs"]
mod tests;

const FAILURE: [&str; 9] = [
    "error",
    "fail",
    "cannot",
    "can't",
    "not found",
    "denied",
    "missing",
    "unable",
    "panic",
];

/// The line without the marks some runtimes put before a crash message.
fn words(line: &str) -> &str {
    line.trim().trim_start_matches('#').trim_start()
}

/// A numbered or `at` frame of a stack trace, or a line with no words.
fn is_frame(line: &str) -> bool {
    let numbered = line.split_once(": ").is_some_and(|(number, rest)| {
        number.bytes().all(|byte| byte.is_ascii_digit())
            && rest
                .split_whitespace()
                .next()
                .is_some_and(|word| word.len() >= 8 && word.bytes().all(|b| b.is_ascii_hexdigit()))
    });
    numbered || line.starts_with("at ") || !line.chars().any(char::is_alphabetic)
}

/// Quoted source and frames are indented; a crash message behind `#` is too,
/// but says so.
fn is_context(line: &str) -> bool {
    line.starts_with(char::is_whitespace) && !line.trim_start().starts_with('#')
}

/// The first line that reads as a failure, or else the last one that is not
/// part of a trace.
pub(super) fn telling(tail: &str) -> Option<&str> {
    let said = || {
        tail.lines()
            .filter(|line| !is_context(line))
            .map(words)
            .filter(|line| !is_frame(line))
    };
    let failure = |line: &&str| {
        let line = line.to_ascii_lowercase();
        FAILURE.iter().any(|one| line.contains(one))
    };
    said()
        .find(failure)
        .or_else(|| said().next_back())
        .or_else(|| tail.lines().map(str::trim).rfind(|line| !line.is_empty()))
}
