//! What the running-work panel and `/work` read from the registry.
//!
//! One typed row per background helper, in the order the panel lists them,
//! with the words of each state said once here so the full-screen drawer and
//! the line surface cannot describe the same helper differently. Nothing here
//! renders: a surface paints a row's `facts`, or prints its `line`.

use super::{BackgroundHelpers, Inner, Row, State, elapsed_text as elapsed_words};
use saya_types::AgentId;
use std::time::{Duration, Instant};

/// How long a finished row stays listed.
pub(crate) const KEEP_FINISHED: Duration = Duration::from_secs(5 * 60);
/// How many finished rows stay listed, whatever their age.
pub(crate) const MAX_FINISHED: usize = 20;
/// What a result says when the working files were rewound after its helper
/// began: said in the result's own body, and in the header of one already
/// queued when the rewind came.
const REWOUND_NOTE: &str = "files were rewound since this ran";
/// The longest task a row shows, in characters.
const MAX_DESCRIPTION: usize = 80;

/// How one listed helper stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HelperState {
    Running,
    /// A call of its own waits for the operator.
    Waiting,
    /// Ended; `queued` while its result has not reached the model yet.
    Done {
        queued: bool,
    },
    Stopped,
    Failed {
        class: Option<String>,
    },
    /// A writing helper ended with `files` changed in its own checkout, which
    /// stay there until the user applies them.
    Written {
        files: usize,
    },
}

/// One background helper as a surface lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HelperRow {
    pub(crate) id: String,
    pub(crate) kind: String,
    /// The task, as one redacted, bounded line.
    pub(crate) description: String,
    pub(crate) state: HelperState,
    pub(crate) elapsed: Duration,
    /// What the helper reported once it ended, redacted and capped: what `↵`
    /// prints in the transcript.
    pub(crate) summary: Option<String>,
}

impl HelperRow {
    /// Whether the helper still works.
    pub(crate) fn is_running(&self) -> bool {
        matches!(self.state, HelperState::Running | HelperState::Waiting)
    }

    /// The words beside the id: `explore · running 1m12s · "map the auth module"`.
    pub(crate) fn facts(&self) -> String {
        let state = match &self.state {
            HelperState::Running => format!("running {}", elapsed_words(self.elapsed)),
            HelperState::Waiting => "waiting for your approval".to_owned(),
            HelperState::Done { queued: true } => "done \u{b7} result queued".to_owned(),
            HelperState::Done { queued: false } => "done \u{b7} result sent".to_owned(),
            HelperState::Written { files } => format!(
                "done \u{b7} changes ready ({})",
                super::writer_state::file_count(*files)
            ),
            HelperState::Stopped => "stopped".to_owned(),
            HelperState::Failed { class: Some(class) } => format!("failed: {class}"),
            HelperState::Failed { class: None } => "failed".to_owned(),
        };
        format!(
            "{} \u{b7} {state} \u{b7} \"{}\"",
            self.kind, self.description
        )
    }

    /// The row as one printed line: `helper-2 · explore · running 1m12s · "…"`.
    pub(crate) fn line(&self) -> String {
        format!("{} \u{b7} {}", self.id, self.facts())
    }
}

/// One redacted line of at most [`MAX_DESCRIPTION`] characters.
fn one_line(text: &str) -> String {
    let clean: String = saya_types::redact(text)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_DESCRIPTION)
        .collect()
}

/// The readable summary inside a stored result body, or the body itself.
fn summary_of(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value.get("summary")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| body.to_owned())
}

impl BackgroundHelpers {
    /// The rows a surface lists now: running, then waiting, then finished,
    /// newest first. Finished rows past their retention are dropped here.
    pub(crate) fn rows(&self) -> Vec<HelperRow> {
        self.rows_at(Instant::now())
    }

    pub(super) fn rows_at(&self, now: Instant) -> Vec<HelperRow> {
        let queued = self.results.len();
        let mut inner = self.lock();
        prune(&mut inner, now);
        // A queued result belongs to the newest helpers that ended with one.
        let mut results: Vec<u64> = inner
            .rows
            .iter()
            .filter(|row| row.result.is_some())
            .map(|row| row.order)
            .collect();
        results.sort_unstable();
        let first_queued = results.len().saturating_sub(queued);
        let mut rows: Vec<(u8, u64, HelperRow)> = inner
            .rows
            .iter()
            .map(|row| {
                let state = match row.state {
                    State::Running if row.waiting > 0 => HelperState::Waiting,
                    State::Running => HelperState::Running,
                    State::Done => match inner.written_files(&row.id) {
                        Some(files) => HelperState::Written { files },
                        None => HelperState::Done {
                            queued: results
                                .iter()
                                .position(|order| *order == row.order)
                                .is_some_and(|at| at >= first_queued),
                        },
                    },
                    State::Failed => HelperState::Failed {
                        class: row.class.clone(),
                    },
                    State::Stopped => HelperState::Stopped,
                };
                let group = match state {
                    HelperState::Running => 0,
                    HelperState::Waiting => 1,
                    _ => 2,
                };
                let elapsed = row
                    .ended
                    .unwrap_or(now)
                    .saturating_duration_since(row.started);
                (
                    group,
                    row.order,
                    HelperRow {
                        id: row.id.as_str().to_owned(),
                        kind: row.kind.clone(),
                        description: one_line(&row.description),
                        state,
                        elapsed,
                        summary: row.result.as_deref().map(summary_of),
                    },
                )
            })
            .collect();
        // Stable: running and waiting keep the order they started in; the
        // finished ones list the newest first.
        rows.sort_by_key(|(group, order, _)| {
            (*group, if *group == 2 { u64::MAX - *order } else { 0 })
        });
        rows.into_iter().map(|(_, _, row)| row).collect()
    }

    /// States that the working files were rewound. Every result already queued
    /// says so when it is read, and so does the result of every helper still
    /// running now: what they saw is not what is on disk. Helpers that start
    /// after the rewind are untouched. The rewind itself is not refused for
    /// them: a reading helper only reads, and a writer never touches the folder.
    pub(crate) fn note_rewind(&self) {
        self.results.mark_rewound();
        let mut inner = self.lock();
        let Inner { rows, writers, .. } = &mut *inner;
        for row in rows {
            // A writing helper works in a checkout of its own: the folder's
            // rewind changes nothing it saw or wrote.
            let writes = writers.iter().any(|writer| writer.id == row.id);
            if row.state == State::Running && !writes {
                row.rewound = true;
            }
        }
    }

    /// States that one of `id`'s own calls waits for the operator (or no
    /// longer does), so its row says so.
    pub(crate) fn note_waiting(&self, id: &str, waiting: bool) {
        if let Some(row) = self
            .lock()
            .rows
            .iter_mut()
            .find(|row| row.id.as_str() == id)
        {
            row.waiting = if waiting {
                row.waiting + 1
            } else {
                row.waiting.saturating_sub(1)
            };
        }
    }

    /// Stops every running helper at the user's word and says how many.
    pub(crate) fn stop_all(&self) -> usize {
        let running: Vec<AgentId> = self
            .lock()
            .rows
            .iter()
            .filter(|row| row.state == State::Running)
            .map(|row| row.id.clone())
            .collect();
        running.iter().filter(|id| self.stop_one(id)).count()
    }
}

/// `body` with the rewind note added: a key of the summary's own object, or a
/// trailing line for a body that is not one.
pub(super) fn rewound_body(body: &str) -> String {
    match serde_json::from_str::<serde_json::Value>(body) {
        Ok(serde_json::Value::Object(mut object)) => {
            object.insert("note".to_owned(), REWOUND_NOTE.into());
            serde_json::Value::Object(object).to_string()
        }
        _ => format!("{body}\n[{REWOUND_NOTE}]"),
    }
}

/// Drops the finished rows past [`KEEP_FINISHED`], then all but the newest
/// [`MAX_FINISHED`]. A row whose waiter task still runs stays: the session's
/// end joins it.
fn prune(inner: &mut Inner, now: Instant) {
    let settled = |row: &Row| {
        row.ended.is_some()
            && row
                .task
                .as_ref()
                .is_none_or(tokio::task::JoinHandle::is_finished)
    };
    inner.rows.retain(|row| {
        !(settled(row)
            && row
                .ended
                .is_some_and(|ended| now.saturating_duration_since(ended) > KEEP_FINISHED))
    });
    let mut finished: Vec<u64> = inner
        .rows
        .iter()
        .filter(|row| settled(row))
        .map(|row| row.order)
        .collect();
    if finished.len() > MAX_FINISHED {
        finished.sort_unstable();
        let cut = finished[finished.len() - MAX_FINISHED];
        inner.rows.retain(|row| !(settled(row) && row.order < cut));
    }
}

#[cfg(test)]
impl BackgroundHelpers {
    /// A running row without a child behind it, for the view's own tests.
    pub(crate) fn push_for_test(&self, id: AgentId, kind: &str, description: &str) {
        let mut inner = self.lock();
        inner.live += 1;
        inner
            .rows
            .push(Row::new(id, kind.to_owned(), description.to_owned(), None));
    }

    /// Makes `id` have ended `by` ago.
    pub(crate) fn age_for_test(&self, id: &AgentId, by: Duration) {
        if let Some(row) = self.lock().rows.iter_mut().find(|row| &row.id == id) {
            row.ended = Some(Instant::now() - by);
        }
    }
}
