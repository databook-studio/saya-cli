//! One function from [`PreferenceOutcome`] to `(exit code, message)`, so the
//! surfaces cannot disagree about what an outcome says. Success exits 0; every
//! refusal exits 2 with a one-sentence remedy.

use super::{PreferenceOutcome, PreferenceRefusal};
use saya_store::{MemoryItem, MemoryScope};
use std::path::Path;

/// Stated on `list` and `add` outputs.
pub(crate) const RETENTION_NOTE: &str = "These are choices you asked Saya to remember. They never grant permissions and are stored separately from database knowledge (`saya contracts`).";

/// Every refusal or failure of `saya preferences` is the documented usage
/// class; success is 0.
pub(crate) const EXIT_PREFERENCES_ERROR: i32 = 2;

/// Renders one outcome: the exit code (0 success, 2 refusal) and the
/// message. Never prompts, never reads stdin.
pub(crate) fn render(outcome: &PreferenceOutcome) -> (i32, String) {
    match outcome {
        PreferenceOutcome::Added(item) => (
            0,
            format!("Added preference {}.\n{RETENTION_NOTE}", item.id.as_str()),
        ),
        PreferenceOutcome::Listed { file, root, items } => {
            (0, render_list(file, root.as_deref(), items))
        }
        PreferenceOutcome::Edited(item) => (
            0,
            format!("Edited preference {}.\n{RETENTION_NOTE}", item.id.as_str()),
        ),
        PreferenceOutcome::Forgotten { existed, id } => {
            if *existed {
                (0, format!("Forgot preference {id}."))
            } else {
                // A missing id is a refusal, consistent with
                // `sessions delete` and `investigation delete`.
                (
                    EXIT_PREFERENCES_ERROR,
                    format!(
                        "Nothing was removed: no preference {id} here. \
                         Run `saya preferences list` to see the current ids."
                    ),
                )
            }
        }
        PreferenceOutcome::ForgottenAll(removed) => (0, format!("Forgot {removed} preferences.")),
        PreferenceOutcome::Refused(refusal) => (EXIT_PREFERENCES_ERROR, refusal_message(refusal)),
    }
}

/// The listing: the everywhere section, then this project's, one line per
/// choice, and where the file is.
fn render_list(file: &Path, root: Option<&Path>, items: &[MemoryItem]) -> String {
    let file = format!("File: {}", file.display());
    if items.is_empty() {
        let (place, flag) = match root {
            Some(root) => (root.display().to_string(), ""),
            None => ("everywhere".to_owned(), " --everywhere"),
        };
        return format!(
            "Nothing remembered for {place}. Add one with: \
             saya preferences add{flag} \"<text>\"\n{file}"
        );
    }
    let mut lines = Vec::new();
    let mut section = None;
    for item in items {
        if section != Some(&item.scope) {
            section = Some(&item.scope);
            lines.push(match &item.scope {
                MemoryScope::Everywhere => "Everywhere:".to_owned(),
                MemoryScope::Project(root) => format!("{root}:"),
            });
        }
        lines.push(format!("{}  {}", item.id.as_str(), item.text));
    }
    lines.push(file);
    lines.push(RETENTION_NOTE.to_owned());
    lines.join("\n")
}

/// Every refusal states one remedy.
fn refusal_message(refusal: &PreferenceRefusal) -> String {
    match refusal {
        PreferenceRefusal::NoWorktree => {
            "no project worktree here: run this inside a project folder, or use --everywhere"
                .to_owned()
        }
        PreferenceRefusal::TextNotAccepted => {
            "not accepted: a preference must be 1–1024 bytes of plain text without control \
             characters, and must not look like a secret (keys, tokens, passwords, \
             credentials in URLs)"
                .to_owned()
        }
        PreferenceRefusal::TooMany => {
            "this section already holds the 64-preference limit: forget one with \
             `saya preferences forget <id>` and add again"
                .to_owned()
        }
        PreferenceRefusal::TooMuchText => {
            "this section is at the 16 KiB aggregate cap: shorten the text or forget some \
             preferences first"
                .to_owned()
        }
        PreferenceRefusal::NotFound => {
            "no preference with that id here: run `saya preferences list` and copy an id from it"
                .to_owned()
        }
        PreferenceRefusal::InvalidId => {
            "that is not a preference id (they look like `pp-` followed by 32 hex characters): \
             copy an id from `saya preferences list`"
                .to_owned()
        }
        PreferenceRefusal::Unavailable(reason) => reason.clone(),
    }
}
