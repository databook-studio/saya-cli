// The surface's half of one line session: the run it is on now, the boundary a
// turn of it crosses when the surface's own loop drove that turn, and the
// compaction and clear a surface states on the live run (`line.rs`).
//
// The full-screen surface holds the same `Line` the line loop drives — the
// transcript, the compaction and the rollover — and drives its own turn through
// it, so `/clear`, `/compact` and `/rotate` perform the line front's own
// operations on the live run rather than on the run that follows. What differs
// is only who reads the settled turn: the line loop reads its terminal front
// ([`Line::send`], `surface_send.rs`), and this surface reads its own queue
// ([`Line::settled`]). The run a state change gives up is `restate.rs`, and the
// session a `/resume` opens in place of this one is `surface_resume.rs`.

impl Line {
/// The chat session a turn of this run is sent to — the run the session is
/// on now, which a rollover replaced.
pub(crate) fn chat(&self) -> Option<Arc<ChatSession>> {
    self.run.as_ref().map(Run::chat)
}

/// The turns this session settled, as the saved record keeps them: what the
/// surface copies into the session's state so the exit save writes them.
pub(crate) fn settled_turns(&self) -> Vec<saya_store::RedactedTurn> {
    self.transcript.record().turns.clone()
}

/// The run's one mode cell: what a surface states a mode on.
pub(crate) fn mode_cell(&self) -> Option<ModeCell> {
    self.run.as_ref().map(Run::mode_cell)
}

/// The review posture on this run's cell for one turn, or none for a normal one.
pub(crate) fn review_posture(
    &self,
    review: bool,
) -> Result<Option<crate::chat::review_posture::ReviewPosture>, &'static str> {
    if !review {
        return Ok(None);
    }
    let cell = self.mode_cell().ok_or(ENDED)?;
    crate::chat::review_posture::ReviewPosture::enter(&cell).map(Some)
}

/// The port this run's turns run through, for the operations a surface states
/// without running a turn.
pub(crate) fn run_port(&self) -> Option<Arc<dyn RunPort>> {
    self.run.as_ref().map(Run::run_port)
}

/// The profile this run was configured on and could not open, when there is
/// one: a surface names the absence.
pub(crate) fn skipped_primary(&self) -> Option<&str> {
    self.run.as_ref().and_then(Run::skipped_primary)
}

/// The run's own checkpoints: the rewind an edited resend performs, through
/// exactly the store `/undo` reads.
pub(crate) fn checkpoints(&self) -> Option<crate::chat::RunCheckpoints> {
    self.run
        .as_ref()
        .map(|run| crate::chat::RunCheckpoints::new(Arc::clone(run.job())))
}

/// The run's job, for a surface that reads what the run composed.
pub(crate) fn run_job(&self) -> Option<Arc<crate::commands::coding::NativeCodingJob>> {
    self.run.as_ref().map(|run| Arc::clone(run.job()))
}

/// The grants the run's operator holds for the session: the "yes for this run"
/// answers, shared by the root and every helper.
pub(crate) fn session_grants(&self) -> Option<saya_agent::SessionGrants> {
    self.run.as_ref().and_then(Run::grants)
}

/// The run's running work: what `/work`, `/bg` and `/stop` list, start and
/// stop, through the one operation both surfaces share.
pub(crate) fn work(&self) -> Option<crate::chat::RunWork> {
    self.run
        .as_ref()
        .map(|run| crate::chat::RunWork::new(Arc::clone(run.job())))
}

/// One operator message, as a turn of the run the session is on now, and the
/// boundary that follows it: the turn's own report is what the surface's front
/// read from it, never a second read of the engine.
pub(crate) async fn turn(&mut self, message: String, front: &crate::front::tui::run_front::Forward) -> Said {
    self.turn_as(message, front, false).await
}

/// [`turn`](Self::turn); with `review` it is held read-only until it settles
/// on every way out (`/review`).
pub(crate) async fn turn_as(&mut self, message: String, front: &crate::front::tui::run_front::Forward, review: bool) -> Said {
    // A state change the run could not be prepared for fails this message the
    // same way: a turn that ended in failure, with the message held.
    if let Err(words) = self.unblocked().await {
        front.emit(crate::chat::ChatEvent::TurnEnded(ChatOutcome::Failed {
            message: words,
        }));
        let _ = front.take_settled();
        return Said::Nothing;
    }
    let Ok(named) = self.read_documents(&message).await else {
        // Stopped before anything was sent: the turn ends as a cancelled one.
        front.emit(crate::chat::ChatEvent::TurnEnded(ChatOutcome::Cancelled));
        let _ = front.take_settled();
        return Said::Nothing;
    };
    let Outgoing { said: message, sent, .. } = match self.composed(message, named) {
        Ok(outgoing) => outgoing,
        Err(words) => return Said::Error(words),
    };
    let Some(session) = self.chat() else {
        return Said::Error(ENDED.to_owned());
    };
    // The run is the one that is open now, so its cell is the one narrowed; the
    // guard returns it when this turn ends, however it ends.
    let posture = match self.review_posture(review) {
        Ok(posture) => posture,
        Err(words) => {
            front.emit(crate::chat::ChatEvent::TurnEnded(ChatOutcome::Failed {
                message: words.to_owned(),
            }));
            let _ = front.take_settled();
            return Said::Nothing;
        }
    };
    // A message the session holds rather than runs belongs to the turn after it:
    // nothing settled here, so nothing crosses the boundary.
    if !matches!(session.send(sent).await, crate::chat::Admission::Ran) {
        return Said::Nothing;
    }
    let Some(settled) = front.take_settled() else {
        return Said::Nothing;
    };
    // Given back before the boundary, which may replace the run: the review's
    // posture is this turn's, not the session's.
    drop(posture);
    self.settled(&message, &settled).await
}

/// Replace the last turn with an edited message: the previous turn's file
/// changes are rewound through the run's own checkpoints — skipping a file
/// another run changed since, and naming it — before the edited line runs.
/// The visible transcript drops the old turn, so the next run replays the
/// edited conversation, not both.
pub(crate) async fn replace_last(
    &mut self,
    message: String,
    front: &crate::front::tui::run_front::Forward,
) -> Said {
    let checkpoints = self.checkpoints();
    Self::rewind_last(
        &mut self.transcript,
        checkpoints.as_ref().map(|run| run as &dyn crate::chat::Checkpoints),
        front,
    )
    .await;
    self.turn(message, front).await
}

/// The rewind half of a replace: drop the replaced turn from the conversation,
/// then put its file changes back through the run's own checkpoints. The
/// confirmation line names what was restored and what another run changed; a
/// refusal is said too, and never stops the edited line from running.
pub(crate) async fn rewind_last(
    transcript: &mut crate::chat::Transcript,
    checkpoints: Option<&dyn crate::chat::Checkpoints>,
    front: &crate::front::tui::run_front::Forward,
) {
    transcript.forget_last();
    let Some(checkpoints) = checkpoints else {
        return;
    };
    // A replaced turn that moved no file has nothing to put back: undoing would
    // take the turn before it.
    if !checkpoints.last_turn_edited() {
        return;
    }
    // A turn is not running: this operation is queued behind the previous
    // one, and the edited message has not started yet.
    match crate::chat::undo(checkpoints, false).await {
        Ok(words) => front.note(words),
        // Nothing to rewind is still worth stating, and the edited line still
        // runs: the operator asked for it.
        Err(refusal) => front.note(refusal.sentence()),
    }
}

/// The turn a surface's own loop drove, as its front read it: the same
/// boundary a line turn crosses, on the outcome and the words the surface
/// took from its own queue.
pub(crate) async fn settled(
    &mut self,
    prompt: &str,
    settled: &crate::front::SettledTurn,
) -> Said {
    self.settled += 1;
    let outcome = self.recorded(&settled.outcome);
    self.note_ending(&outcome);
    let output = self.run.as_ref().and_then(Run::take_output);
    self.boundary(&outcome, output, prompt, &settled.record)
        .await
}

/// What the turn that just ran is recorded as. A surface may see a stop
/// that arrived after the whole answer (during the learning call): the turn
/// was answered.
pub(super) fn recorded(&self, outcome: &ChatOutcome) -> ChatOutcome {
    let answered = (self.run.as_ref()).is_some_and(|run| run.job().take_answered());
    match outcome {
        ChatOutcome::Cancelled if answered => ChatOutcome::Answered,
        other => other.clone(),
    }
}

/// The run's own account of a turn that did not answer, or the outcome's
/// when the run has none.
fn note_ending(&mut self, outcome: &ChatOutcome) {
    let run = self.run.as_ref();
    // Read before the boundary, which may replace the run.
    self.data_derived = run.is_some_and(|run| run.job().turn_data_derived());
    self.left_unused = run.map_or_else(Vec::new, |run| run.job().data_hold().said());
    let told = run.and_then(|run| run.job().take_unfinished());
    self.ended = crate::turn_ending::of_outcome(outcome)
        .map(|stated| told.map_or(stated, |unfinished| unfinished.ending));
}

/// `/compact`: one compaction now, whether or not a turn crossed the
/// threshold — the operator's own ask, through the same operation.
pub(crate) async fn compact(&mut self) -> Said {
    self.compact_counted().await.0
}

/// The same compaction, with the number of turns it folded: what a surface
/// says the new run carries.
pub(crate) async fn compact_counted(&mut self) -> (Said, usize) {
    let Some(next) = self.next() else {
        return (Said::Error(ENDED.to_owned()), 0);
    };
    let turns = self.transcript.turns().len();
    let bounded = boundary::forced(
        &self.compaction,
        &self.rollover,
        &mut self.run,
        &mut self.transcript,
        || next.compose(),
    )
    .await;
    let summarised = matches!(bounded, Bounded::Rolled { .. });
    let said = self.take(bounded).await;
    let kept = crate::interactive::session::continuation::compaction::manual::COMPACT_KEEP_TAIL_TURNS;
    (said, if summarised { turns.saturating_sub(kept) } else { 0 })
}

/// `!command`: one command the user typed, run in the run's own shell under
/// the policy a model call meets. What it printed is noted for the next
/// message's request; no turn starts.
pub(crate) async fn bang(&mut self, command: &str) -> crate::chat::bang::Ran {
    use crate::chat::bang::Ran;
    let Some(run) = self.run.as_ref() else {
        return Ran::refused(command, ENDED);
    };
    let ran = match run.job().run_user_shell(command).await {
        Ok(result) => Ran::from_result(command, &result),
        Err(reason) => Ran::refused(command, reason),
    };
    self.notes.push(&ran);
    ran
}

/// `/clear`: the latch is re-armed and the conversation rolls away — the
/// chat layer's own clear, then the rollover it asks for.
pub(crate) async fn clear(&mut self) -> Said {
    self.compaction.clear();
    self.notes.clear();
    self.parts.documents.clear();
    let Some(next) = self.next() else {
        return Said::Nothing;
    };
    let bounded =
        boundary::cleared(&self.rollover, &mut self.run, &mut self.transcript, || {
            next.compose()
        })
        .await;
    self.take(bounded).await
}
}
