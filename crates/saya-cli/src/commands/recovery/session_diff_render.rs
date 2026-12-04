//! The words of the whole-session diff: one header per file, then its rows. The
//! slash command prints this text and the TUI pane paints the same lines, so a
//! file reads one way on every surface.

use super::session_diff::{Body, Fate, FileChange, MAX_FILES, SessionDiff};

/// What a session that changed no recorded file says.
pub(crate) const NOTHING: &str = "This session has changed no recorded file.";

impl FileChange {
    /// The header line of this file: its path, then what became of it.
    pub(crate) fn header(&self) -> String {
        let note = if self.on_disk {
            " · changed on disk since Saya's last edit"
        } else {
            ""
        };
        let path = &self.path;
        match &self.body {
            Body::Rows {
                added,
                removed,
                rows,
            } if rows.is_empty() => format!(
                "{path}  [+{added} −{removed}]  {} · no line changes to show{note}",
                self.fate.word()
            ),
            Body::Rows { added, removed, .. } => {
                format!("{path}  [+{added} −{removed}]  {}{note}", self.fate.word())
            }
            Body::Cut { added, removed } => format!(
                "{path}  [+{added} −{removed}]  {} · rows not shown (output limit){note}",
                self.fate.word()
            ),
            Body::Binary {
                before_bytes,
                now_bytes,
            } => {
                format!("{path}  binary · {before_bytes} → {now_bytes} bytes · not shown{note}")
            }
            Body::Unreadable(why) => format!("{path}  {} · {why}{note}", self.fate.word()),
        }
    }

    /// The diff rows this file shows; none for a file shown by name.
    pub(crate) fn rows(&self) -> &[String] {
        match &self.body {
            Body::Rows { rows, .. } => rows,
            _ => &[],
        }
    }
}

impl Fate {
    fn word(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Edited => "edited",
            Self::Deleted => "deleted",
        }
    }
}

impl SessionDiff {
    /// The title line: how many files, and what the diff is against.
    pub(crate) fn title(&self) -> String {
        let files = self.files.len();
        let noun = if files == 1 { "file" } else { "files" };
        format!("Session changes: {files} {noun} (net, first recorded version against now)")
    }

    /// The line that says how many files were left out, if any.
    pub(crate) fn withheld(&self) -> Option<String> {
        (self.more_files > 0).then(|| {
            format!(
                "+{} more files not shown (limit {MAX_FILES})",
                self.more_files
            )
        })
    }

    /// Nothing to show: no file shown and none left out.
    pub(crate) fn is_empty(&self) -> bool {
        self.files.is_empty() && self.more_files == 0
    }
}

/// The text a surface without a pane prints.
pub(crate) fn render_session_diff(diff: &SessionDiff) -> String {
    let mut lines = vec![diff.title()];
    for file in &diff.files {
        lines.push(file.header());
        lines.extend(file.rows().iter().map(|row| format!("  {row}")));
    }
    lines.extend(diff.withheld());
    lines.join("\n")
}
