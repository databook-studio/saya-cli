//! One line of a message that leaves the process.

/// Redacted, one line, bounded: what may be shown or sent as a message.
pub(crate) fn one_line(message: &str) -> String {
    let redacted = saya_types::redact(message);
    let line = redacted.lines().next().unwrap_or_default().trim();
    line.chars().take(500).collect()
}
