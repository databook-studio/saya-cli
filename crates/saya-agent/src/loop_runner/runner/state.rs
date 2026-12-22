use crate::{
    ActorCorrelationDigest, AgentEventSink, AgentRequest, ApprovalDecider, CancellationToken,
    ChatMessage, ChatProvider, CorrelationId, EffectAdmission, TokenUsage, ToolDefinition,
    ToolExecutor,
};

use crate::loop_runner::{
    AgentLimits, AgentOutput, ProgressHandle, ProgressStop, progress::ProgressClassifier,
};

/// How many model turns the clean wind-down gets: one to update the
/// checklist and one to write the summary. Bounded, so a model that ignores
/// the instruction cannot keep the job alive.
const FINAL_TURN_TURNS: u32 = 2;

pub(in crate::loop_runner) struct FinalTurn {
    pub(in crate::loop_runner::runner) stop: ProgressStop,
    pub(in crate::loop_runner::runner) turns_left: u32,
}

pub(in crate::loop_runner) struct RunState<'a> {
    /// Steers drained into `messages` but not yet reported to the front; the
    /// next request accepted for sending reports them as `Steered`.
    pub(in crate::loop_runner) pending_steered: u32,
    /// The steering the surface sends into this turn, read before every request
    /// and once more when the model answers, so a steer is never left behind.
    pub(in crate::loop_runner) mailbox: Option<crate::loop_runner::steering::AgentMailbox>,
    /// Finished background helpers' results, read at the same boundary as the
    /// mailbox and reported once a request carrying them is accepted.
    pub(in crate::loop_runner) background:
        Option<crate::loop_runner::background_results::BackgroundResults>,
    /// The configured check, polled at the same boundary and before a turn ends.
    pub(in crate::loop_runner) checks: Option<crate::loop_runner::check_results::CheckResults>,
    pub(in crate::loop_runner) progress: Option<ProgressClassifier>,
    pub(in crate::loop_runner) progress_report: Option<ProgressHandle>,
    /// The per-slice wait for a background exit on a headless run. `None`
    /// ends a no-tool-call turn as it always did.
    pub(in crate::loop_runner) background_wait: Option<std::time::Duration>,
    pub(in crate::loop_runner) final_turn: Option<FinalTurn>,
    /// The last assistant text, kept so a forced wind-down can still return
    /// something the model wrote.
    pub(in crate::loop_runner) last_assistant_text: String,
    pub(in crate::loop_runner) provider: &'a dyn ChatProvider,
    pub(in crate::loop_runner) tools: &'a dyn ToolExecutor,
    pub(in crate::loop_runner) request: AgentRequest,
    pub(in crate::loop_runner) definitions: Vec<ToolDefinition>,
    pub(in crate::loop_runner) limits: AgentLimits,
    pub(in crate::loop_runner) approval: &'a dyn ApprovalDecider,
    pub(in crate::loop_runner) sink: &'a dyn AgentEventSink,
    pub(in crate::loop_runner) cancellation: CancellationToken,
    pub(in crate::loop_runner) request_preflight:
        Option<crate::loop_runner::RequestPreflightConfig>,
    pub(in crate::loop_runner) effect_admission: Option<&'a dyn EffectAdmission>,
    pub(in crate::loop_runner) require_physical_effect_admission: bool,
    pub(in crate::loop_runner) conversation_correlation: CorrelationId,
    pub(in crate::loop_runner) invocation_correlation: CorrelationId,
    pub(in crate::loop_runner) actor_correlation: Option<ActorCorrelationDigest>,
    pub(in crate::loop_runner) request_ordinal: u64,
    /// An assistant reply has been committed to `messages` in this run. The
    /// first request of a run (and a continuation after a discarded reply)
    /// has none, which is the adaptive policy's "think hard" arm.
    pub(in crate::loop_runner) assistant_replies_in_run: bool,
    /// Cuts since the last completed reply. A cut answers with its own
    /// continuation allowance, and a reply resets the count so cuts spread
    /// over a long run never exhaust it.
    pub(in crate::loop_runner) consecutive_stream_cuts: u32,
    /// The trailing results of the previous request contained a diagnostic
    /// failure. A second consecutive one thinks medium instead of high.
    pub(in crate::loop_runner) previous_diagnostic_failure: bool,
    pub(in crate::loop_runner) messages: Vec<ChatMessage>,
    /// Where the history policy's settled region ends, remembered across
    /// requests so a batch rewrite happens rarely.
    pub(in crate::loop_runner) history_stub: crate::loop_runner::output::HistoryStubState,
    pub(in crate::loop_runner) checkpoint: crate::loop_runner::coding_checkpoint::CodingCheckpoint,
    pub(in crate::loop_runner) ordinary_history_pairs: usize,
    pub(in crate::loop_runner) protected_prefix_len: usize,
    pub(in crate::loop_runner) events: Vec<crate::AgentEvent>,
    pub(in crate::loop_runner) used_bounded_sql_query: bool,
    pub(in crate::loop_runner) tool_metadata: Vec<crate::ToolMetadata>,
    pub(in crate::loop_runner) usage: TokenUsage,
    pub(in crate::loop_runner) continuation_count: u32,
    pub(in crate::loop_runner) pending_continuation:
        Option<crate::loop_runner::receive::ContinuationProgress>,
    pub(in crate::loop_runner) failed: crate::loop_runner::failed_statements::FailedStatements,
    pub(in crate::loop_runner) last_successful_sql: Option<String>,
    pub(in crate::loop_runner) designation: crate::loop_runner::designation::State,
}

impl RunState<'_> {
    /// The adaptive policy's "think hard" arm: no assistant reply has been
    /// committed, and no cut has already discarded one. A request after a cut
    /// is not the run's first request — the model already planned once.
    pub(in crate::loop_runner) fn first_request(&self) -> bool {
        !self.assistant_replies_in_run && self.consecutive_stream_cuts == 0
    }

    /// Offers the run to the provider's stronger endpoint. `true` when it
    /// moved: the move is announced and the guards start over, so the stronger
    /// endpoint is not wound down for the stretch the weaker one spent.
    pub(in crate::loop_runner::runner) async fn escalate(
        &mut self,
        trigger: crate::EscalationTrigger,
    ) -> bool {
        let Some(change) = self.provider.escalate(trigger).await else {
            return false;
        };
        crate::loop_runner::emit(
            &mut self.events,
            self.sink,
            crate::AgentEvent::ModelRouteChanged { change },
        )
        .await;
        if let Some(classifier) = self.progress.as_mut() {
            classifier.clear_stop();
        }
        true
    }

    /// The same call failed several times in a row since the last look.
    pub(in crate::loop_runner::runner) fn take_failure_streak(&mut self) -> bool {
        self.progress
            .as_mut()
            .is_some_and(ProgressClassifier::take_failure_streak)
    }

    /// Publishes the classifier's current view to the caller's handle.
    pub(in crate::loop_runner::runner) fn publish_progress(&self, stop: Option<ProgressStop>) {
        if let (Some(classifier), Some(handle)) = (&self.progress, &self.progress_report) {
            handle.publish(classifier.report(), stop);
        }
    }

    /// Ends one model turn for the progress guards and publishes the result.
    pub(in crate::loop_runner::runner) fn finish_progress_turn(&mut self) -> Option<ProgressStop> {
        let cost = self.usage.cost_micros;
        let stop = self
            .progress
            .as_mut()
            .and_then(|classifier| classifier.finish_turn(cost));
        self.publish_progress(stop.clone());
        stop
    }

    /// A repeat stop detected while the turn's tool batch settled.
    pub(in crate::loop_runner::runner) fn take_pending_stop(&mut self) -> Option<ProgressStop> {
        let stop = self
            .progress
            .as_mut()
            .and_then(ProgressClassifier::take_stop);
        if let Some(stop) = &stop {
            self.publish_progress(Some(stop.clone()));
        }
        stop
    }

    /// Winds the job down cleanly: one bounded final phase in which only the
    /// checklist is available, then the candidate is prepared as usual.
    pub(in crate::loop_runner::runner) fn begin_final_turn(&mut self, stop: ProgressStop) {
        self.final_turn = Some(FinalTurn {
            stop: stop.clone(),
            turns_left: FINAL_TURN_TURNS,
        });
        self.definitions
            .retain(|definition| definition.name == "checklist");
        self.messages.push(ChatMessage::text(
            "user",
            crate::loop_runner::progress::final_turn_note(&stop),
        ));
    }

    /// The output a forced wind-down returns when the model did not produce a
    /// final answer within its bounded turns.
    pub(in crate::loop_runner::runner) fn final_output(&mut self) -> AgentOutput {
        AgentOutput {
            answer: std::mem::take(&mut self.last_assistant_text),
            events: std::mem::take(&mut self.events),
            used_bounded_sql_query: self.used_bounded_sql_query,
            tool_metadata: std::mem::take(&mut self.tool_metadata),
            usage: self.usage,
            learning_usage: None,
            truncated: false,
            answer_sql: self.designation.sql.clone(),
        }
    }
}
