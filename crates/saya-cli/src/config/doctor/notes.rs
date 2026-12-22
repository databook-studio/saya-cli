//! The one-section note lines of `config doctor`: ignored overrides, tool
//! spellings, the job check and host commands, split from [`super`].

/// Names the security-critical settings the project layer tried to change and
/// did not get. The one-shot warning is deliberately short, so this is where a
/// user finds out *which* settings were ignored and what to do about it —
/// doctor is the "what is wrong with my setup" command, and this is its
/// subject. Empty when the project layer changed none of them.
pub(super) fn ignored_override_lines(ignored: &[String]) -> Vec<String> {
    if ignored.is_empty() {
        return Vec::new();
    }
    vec![
        format!(
            "ignored from project config: {} (the project layer is untrusted)",
            ignored.join(", ")
        ),
        "  these decide where your API key is sent, whether rows leave the machine,".into(),
        "  and whether read-only enforcement stays on — so a cloned repository does".into(),
        "  not get to set them. Move them to your user config to have them applied,".into(),
        "  or pass --trust-project-config to accept this project's values.".into(),
    ]
}

/// Names the `[tools] allow` entries that use an old tool spelling. The list
/// honours them for one release — a stale spelling narrows the surface exactly
/// as its successor's name does — so doctor is where a user learns which word
/// to write instead, not where the launch fails. Empty when every stated word
/// is current.
pub(super) fn tools_deprecation_lines(notes: &[String]) -> Vec<String> {
    notes
        .iter()
        .map(|note| format!("[tools] allow: {note}"))
        .collect()
}

/// The `[job.check]` line: empty unless a check is configured. Names the
/// program and bounds only; the arguments stay out of the report.
pub(super) fn check_lines(check: Option<&saya_config::ResolvedCheck>) -> Vec<String> {
    check
        .map(|check| {
            vec![format!(
                "job check: {} ({} args, {}s, {} bytes of output); runs after edits, user config only",
                check.program(),
                check.args().len(),
                check.timeout().as_secs(),
                check.max_output_bytes()
            )]
        })
        .unwrap_or_default()
}

/// The `[host_commands]` line: empty unless the section was stated.
pub(super) fn host_commands_lines(commands: &saya_config::ResolvedHostCommands) -> Vec<String> {
    commands
        .retired_note()
        .map(|note| vec![note.to_owned()])
        .unwrap_or_default()
}
