//! The line's thread: the operations the surface hands over, performed one at a
//! time in the order they were asked for.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use tokio::sync::mpsc;

use super::super::line_resume::ResumeAsk;
use super::super::run_cmd_ops::settle;
use super::super::run_front::Forward;
use super::{CLEARED, Current};
use crate::agent::turn_config::PromptOverrides;
use crate::interactive::session::line_chat::{Line, Said};

/// What `/compact` and `/rotate` say the run now holds, with the turns the
/// summary replaced.
fn compacted(turns: usize) -> String {
    format!("conversation compacted: {turns} turns summarised")
}

/// One operation the loop asks the line for. They are performed in the order
/// they arrive, which is the order the operator typed them.
pub(super) enum Op {
    /// One message as a turn; the flag holds it read-only (`/review`).
    Turn(String, bool),
    /// One operator message replacing the last turn: its file changes are
    /// rewound through the line's own checkpoints before the turn runs.
    Replace(String),
    /// `/continue`: the paused turn's continuation, through the session's own
    /// path.
    Continue,
    /// `/clear`, the line front's own clear, on the live run.
    Clear,
    /// `/compact` and `/rotate`: the line front's own compaction.
    Compact,
    /// A command that changed the facts a run is composed from: the open run
    /// is rolled into a successor composed from them, seeded with the
    /// conversation so far.
    Restate(PromptOverrides),
    /// `!command`: the operator's own command; no turn starts.
    Bang(String),
    /// `/resume <id>` and the picker's `↵`: the record this ask names is opened
    /// in place of the session's own, and the run that record states becomes the
    /// one the surface drives.
    Resume(ResumeAsk),
}

/// What the line's thread is built from: the cell it publishes into, the flag
/// a busy session is read from, and the operations waiting for it.
pub(super) struct Worker {
    pub(super) current: Arc<Mutex<Current>>,
    pub(super) busy: Arc<AtomicBool>,
    pub(super) queued: Arc<AtomicUsize>,
    pub(super) queue: mpsc::UnboundedReceiver<Op>,
    pub(super) cancelled: mpsc::UnboundedReceiver<()>,
}

/// Runs the line on its own thread: one operation at a time, in the order they
/// were asked for, on a runtime that drives the chat layer's non-`Send` futures.
pub(super) fn spawn(line: Line, front: Arc<Forward>, worker: Worker) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("surface-line".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    front.say(format!("the session's line could not start: {error}"));
                    return;
                }
            };
            runtime.block_on(async move { drive(line, &front, worker).await });
        })
        .expect("the line's thread starts")
}

/// Performs the operations the loop asks for, one at a time.
async fn drive(line: Line, front: &Forward, worker: Worker) {
    let Worker {
        current,
        busy,
        queued,
        mut queue,
        mut cancelled,
    } = worker;
    let mut line = line;
    current
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .publish(&line);
    while let Some(op) = queue.recv().await {
        queued.fetch_sub(1, Ordering::AcqRel);
        busy.store(true, Ordering::Release);
        match op {
            Op::Turn(message, review) => {
                let said = turn(&mut line, front, message, review, &mut cancelled).await;
                settle(front, said);
            }
            Op::Replace(message) => {
                let said = line.replace_last(message, front).await;
                settle(front, said);
            }
            Op::Continue => continue_turn(&line, front).await,
            Op::Clear => {
                let said = line.clear().await;
                settle(front, said);
                front.note(CLEARED.to_owned());
            }
            Op::Compact => {
                let (said, folded) = line.compact_counted().await;
                settle(front, said);
                if folded > 0 {
                    front.note(compacted(folded));
                }
            }
            Op::Restate(overrides) => {
                let said = line.restate(overrides).await;
                settle(front, said);
            }
            Op::Bang(command) => super::super::direct_shell::run(&mut line, front, &command).await,
            Op::Resume(ask) => {
                line = super::super::line_resume::resume(line, front, ask).await;
            }
        }
        current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .publish(&line);
        keep_turns(&line, front);
        busy.store(false, Ordering::Release);
    }
}

/// Copies the turns the line settled into the session's state, so the exit save
/// and a mid-session save write the conversation: the transcript is the line's,
/// and the record is the state's.
fn keep_turns(line: &Line, front: &Forward) {
    let book = front.book().clone();
    if let Some(book) = book {
        book.lock().unwrap_or_else(PoisonError::into_inner).turns = line.settled_turns();
    }
}

/// One turn, and its own stop: the operator's cancel ends it from here, with the
/// session's own cancel, as the line loop's `select` does. `review`: read-only.
async fn turn(
    line: &mut Line,
    front: &Forward,
    message: String,
    review: bool,
    cancelled: &mut mpsc::UnboundedReceiver<()>,
) -> Said {
    let session = line.chat();
    let documents = line.documents();
    let said = line.turn_as(message, front, review);
    tokio::pin!(said);
    tokio::select! {
        said = &mut said => said,
        Some(()) = cancelled.recv() => {
            // Before the turn starts there is only the reading to stop.
            if documents.stop_reading() {
                return said.await;
            }
            match session {
                Some(session) => session.cancel().await,
                None => return Said::Nothing,
            }
            said.await
        }
    }
}

/// `/continue`: the paused turn's continuation, or the one refusal.
async fn continue_turn(line: &Line, front: &Forward) {
    let Some(session) = line.chat() else {
        return;
    };
    if let Err(refusal) = session.continue_turn().await {
        front.say(refusal.sentence());
    }
}
