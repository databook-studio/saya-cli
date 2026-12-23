//! `/undo` and `/rewind`: the run's own checkpoints, as a chat session sees
//! them.
//!
//! One operation, three surfaces: `saya job rewind`, `/rewind` and `/undo` all
//! restore through the job's checkpoint store and the one restore it already
//! owns (`commands::coding::rewind`). Nothing here writes a file itself —
//! [`Checkpoints`] is what the run answers with — so this module holds the
//! wording and the two rules, never a second rewind.
//!
//! The two rules:
//!
//! * **A session op never runs while a turn runs.** Both commands move files
//!   under the turn in flight, so both refuse with one sentence until it ends.
//! * **`/undo` restores the checkpoint taken before the last editing turn.**
//!   The store records the working checkout before each model request, so one
//!   turn may hold several; the newest of an earlier turn is where it began.
//!
//! Files only: a checkpoint never holds a command, a download or a database
//! effect, and neither command pretends otherwise.

use async_trait::async_trait;

use crate::slash::RewindRequest;

/// What `/undo` answers when a state between could not be checkpointed.
const MISSING: &str = "a state of this run could not be checkpointed, so /undo would go back further \
                       than the last turn: /rewind lists what can be restored";

/// What both commands answer while a turn is running: a session op moves files
/// under the turn, so it waits — it is never queued behind it, and never runs
/// inside it.
pub(crate) const TURN_RUNNING: &str =
    "a turn is running: /undo and /rewind restore files, so they wait until it ends";

/// One checkpoint of the run, as the two commands read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Checkpoint {
    /// The checkpoint's number: what `/rewind <id>` names.
    pub(crate) turn: u32,
    /// How many paths the checkpoint holds.
    pub(crate) files: usize,
    /// The first words of the turn the surface can name for this checkpoint:
    /// the operator's own message, cut short. `None` when the surface has no
    /// words for it — a checkpoint is never given words it did not have.
    pub(crate) first_words: Option<String>,
    /// The run turn it was taken in; `None` on a record that states none.
    pub(crate) run_turn: Option<(u64, u64)>,
}

/// What one restore changed, and what it left as it stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Restored {
    /// The workspace-relative paths written back.
    pub(crate) restored: Vec<String>,
    /// The paths left untouched because another run changed them since this
    /// run last wrote them: never overwritten, always named.
    pub(crate) changed_elsewhere: Vec<String>,
}

/// What `/undo` and `/rewind` ask of the run.
///
/// The run answers with its own checkpoint store, oldest first, and restores
/// through the one rewind operation; a session never reaches a file itself.
#[async_trait]
pub(crate) trait Checkpoints: Send + Sync {
    /// The run's checkpoints, oldest first: the order the rewind operation
    /// lists them in.
    async fn checkpoints(&self) -> Result<Vec<Checkpoint>, String>;

    /// Whether the run's latest turn moved a file.
    fn last_turn_edited(&self) -> bool {
        true
    }

    /// Whether a state after checkpoint `turn` could not be captured, so
    /// going back to it would pass one by unseen.
    fn state_missing_after(&self, _turn: u32) -> bool {
        false
    }

    /// Restores what the run started on, before its first edit.
    async fn restore_start(&self) -> Result<Restored, String> {
        Err("this run's start cannot be restored".to_owned())
    }

    /// Restores `turn` and answers what the restore changed.
    async fn restore(&self, turn: u32) -> Result<Restored, String>;
}

/// Why one of the two commands changed nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// A turn is running: [`TURN_RUNNING`].
    TurnRunning,
    /// No turn of this run has checkpointed anything yet.
    NothingToUndo,
    /// One checkpoint and no earlier one: the state before the run's only
    /// editing turn is the run's baseline, which `/undo` does not state.
    NoEarlierCheckpoint { turn: u32 },
    /// The run holds no checkpoint at all, so there is nothing to restore.
    NoCheckpoint,
    /// The id named no checkpoint of this run.
    UnknownCheckpoint(String),
    /// The run refused the restore, in its own words.
    Refused(String),
}

impl Refusal {
    /// The sentence the operator reads. One wording per refusal, so a listing
    /// and a refused restore cannot describe the same state differently.
    pub(crate) fn sentence(&self) -> String {
        match self {
            Self::TurnRunning => TURN_RUNNING.to_owned(),
            Self::NothingToUndo => {
                "no turn of this run has edited a file yet, so there is nothing to undo".to_owned()
            }
            Self::NoEarlierCheckpoint { turn } => format!(
                "the checkpoints before {turn} were dropped, so /undo cannot tell where the last \
                 turn began: `saya job rewind <job> --baseline` restores the run's baseline"
            ),
            Self::NoCheckpoint => {
                "this run has taken no checkpoint yet: /rewind has nothing to restore".to_owned()
            }
            Self::UnknownCheckpoint(id) => {
                format!("{id} names no checkpoint of this run: /rewind lists its checkpoints")
            }
            Self::Refused(words) => words.clone(),
        }
    }
}

/// `/undo`: restore the files the last turn edited, and name them.
pub(crate) async fn undo(
    checkpoints: &dyn Checkpoints,
    turn_running: bool,
) -> Result<String, Refusal> {
    let all = list(checkpoints, turn_running).await?;
    // A turn that wrote more than once holds more than one checkpoint: the one
    // before the turn is the newest of any other turn.
    let index = all.last().and_then(|last| {
        all.iter().rposition(|earlier| {
            earlier.turn != last.turn
                && (last.run_turn.is_none() || earlier.run_turn != last.run_turn)
        })
    });
    let missing = |turn| {
        checkpoints
            .state_missing_after(turn)
            .then(|| Refusal::Refused(MISSING.to_owned()))
    };
    let Some(index) = index else {
        if let Some(refusal) = missing(0) {
            return Err(refusal);
        }
        return match all.first() {
            None => Err(Refusal::NothingToUndo),
            // With the oldest checkpoints dropped, the start is further back
            // than this turn's beginning.
            Some(first) if first.turn != 1 => {
                Err(Refusal::NoEarlierCheckpoint { turn: first.turn })
            }
            Some(_) => {
                let paths = checkpoints
                    .restore_start()
                    .await
                    .map_err(Refusal::Refused)?;
                Ok(restored_start(&paths))
            }
        };
    };
    let target = &all[index];
    if let Some(refusal) = missing(target.turn) {
        return Err(refusal);
    }
    let paths = checkpoints
        .restore(target.turn)
        .await
        .map_err(Refusal::Refused)?;
    Ok(restored("undid the last turn's edits", target.turn, &paths))
}

/// `/rewind`: the run's checkpoints newest first, or one of them restored.
pub(crate) async fn rewind(
    checkpoints: &dyn Checkpoints,
    request: &RewindRequest,
    turn_running: bool,
) -> Result<String, Refusal> {
    let all = list(checkpoints, turn_running).await?;
    let id = match request {
        RewindRequest::List => return Ok(listing(&all)),
        RewindRequest::Restore(id) => id,
    };
    if all.is_empty() {
        return Err(Refusal::NoCheckpoint);
    }
    let target = all
        .iter()
        .find(|checkpoint| checkpoint.turn.to_string() == *id)
        .ok_or_else(|| Refusal::UnknownCheckpoint(id.clone()))?;
    let paths = checkpoints
        .restore(target.turn)
        .await
        .map_err(Refusal::Refused)?;
    Ok(restored("restored the checkpoint", target.turn, &paths))
}

/// The run's checkpoints, unless a turn is running: both commands read them
/// from the run, and a turn's own checkpoint is not taken yet while it runs.
async fn list(
    checkpoints: &dyn Checkpoints,
    turn_running: bool,
) -> Result<Vec<Checkpoint>, Refusal> {
    if turn_running {
        return Err(Refusal::TurnRunning);
    }
    checkpoints.checkpoints().await.map_err(Refusal::Refused)
}

/// The listing: every checkpoint, newest first, with what it holds and the
/// words of the turn the surface can name for it.
fn listing(all: &[Checkpoint]) -> String {
    if all.is_empty() {
        return format!(
            "This run has no checkpoints yet.\n{}",
            Refusal::NoCheckpoint.sentence()
        );
    }
    let mut text = String::from("This run's checkpoints, newest first:");
    for checkpoint in all.iter().rev() {
        let files = if checkpoint.files == 1 {
            "1 file".to_owned()
        } else {
            format!("{} files", checkpoint.files)
        };
        let words = match checkpoint.first_words.as_deref() {
            Some(words) => format!(" · \"{words}\""),
            None => String::new(),
        };
        text.push_str(&format!("\n  {} · {files}{words}", checkpoint.turn));
    }
    text.push_str("\n/rewind <id> restores one; /undo undoes the last turn's edits.");
    text
}

/// What a restore answers: the files it put back, by name, and the files it
/// left as they stand because another run changed them since.
fn restored(lead: &str, turn: u32, paths: &Restored) -> String {
    if paths.restored.is_empty() && paths.changed_elsewhere.is_empty() {
        return format!("{lead}: checkpoint {turn} already holds every file, so nothing changed");
    }
    if paths.restored.is_empty() {
        return format!(
            "{lead}: checkpoint {turn} changed nothing — {}",
            skipped(&paths.changed_elsewhere)
        );
    }
    let mut text = format!(
        "{lead}: restored {} from checkpoint {turn}",
        paths.restored.join(", ")
    );
    if !paths.changed_elsewhere.is_empty() {
        text.push_str("; ");
        text.push_str(&skipped(&paths.changed_elsewhere));
    }
    text
}

/// What restoring the run's start answers.
fn restored_start(paths: &Restored) -> String {
    let lead = "undid the last turn's edits";
    let mut said = match paths.restored.as_slice() {
        [] => format!("{lead}: nothing changed"),
        files => format!(
            "{lead}: restored {} to what it held before the run's first edit",
            files.join(", ")
        ),
    };
    if !paths.changed_elsewhere.is_empty() {
        said.push_str("; ");
        said.push_str(&skipped(&paths.changed_elsewhere));
    }
    said
}

/// The one sentence a skipped path gets: never overwritten, always named.
fn skipped(paths: &[String]) -> String {
    format!("changed since by another run: {}", paths.join(", "))
}

#[cfg(test)]
#[path = "ops_rewind_fixture.rs"]
mod fixture;

#[cfg(test)]
#[path = "ops_rewind_undo_tests.rs"]
mod undo_tests;

#[cfg(test)]
#[path = "ops_rewind_rewind_tests.rs"]
mod rewind_tests;
