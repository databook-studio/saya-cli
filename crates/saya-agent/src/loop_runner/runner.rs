use crate::{
    AgentMetric, AgentMetricOutcome, AgentMetricPhase, ChatMessage, CorrelationId, TokenUsage,
};

use super::{
    AgentError, AgentOutput, PartialOutput, admission, budget_output, control, invocation,
    progress::ProgressClassifier, salvage, turn,
};

pub(super) mod background;
mod note;
mod state;

use note::refresh_turn_note;
pub(super) use state::RunState;

pub(super) async fn run_agent_inner(
    invocation: invocation::AgentRunInvocation<'_>,
) -> Result<AgentOutput, AgentError> {
    let conversation_correlation = invocation.answering.as_ref().map_or_else(
        CorrelationId::next,
        control::AnsweringScope::conversation_correlation,
    );
    let invocation_correlation = CorrelationId::next();
    if let Some(scope) = invocation.answering.clone() {
        let mut admission = scope.lock().await?;
        admission.begin_invocation();
        run_agent_loop(
            invocation,
            &mut admission,
            conversation_correlation,
            invocation_correlation,
        )
        .await
    } else {
        let mut admission = admission::Admission::new(super::AnsweringLimits::default(), false);
        run_agent_loop(
            invocation,
            &mut admission,
            conversation_correlation,
            invocation_correlation,
        )
        .await
    }
}

async fn run_agent_loop(
    invocation: invocation::AgentRunInvocation<'_>,
    admission: &mut admission::Admission,
    conversation_correlation: CorrelationId,
    invocation_correlation: CorrelationId,
) -> Result<AgentOutput, AgentError> {
    let invocation::AgentRunInvocation {
        mailbox,
        background,
        checks,
        provider,
        tools,
        request,
        definitions,
        limits,
        approval,
        sink,
        cancellation,
        answering,
        deferred_budget,
        request_preflight,
        effect_admission,
        require_physical_effect_admission,
        actor_correlation,
        authority_refusal_context,
        context_preamble,
        progress_report,
        background_wait,
        user_images,
    } = invocation;
    // A move between endpoints never outlives the run it served; a run that
    // starts elsewhere than the provider's own (a review) says where.
    let started_on = provider.begin_run();
    let controlled = answering.is_some();
    admission.initialize(sink).await;
    if let Some(change) = started_on {
        sink.emit(crate::AgentEvent::ModelRouteChanged { change })
            .await;
    }
    if controlled {
        admission.check(&cancellation)?;
    }
    // An image the provider's adapter cannot send is refused here, before the
    // first request and in one line naming the provider — never dropped.
    if !user_images.is_empty() && !provider.carries_user_images() {
        return Err(AgentError::Provider(crate::ProviderError::Request(
            format!(
                "{} cannot send images in a message; nothing was sent",
                provider.name()
            ),
        )));
    }
    let assembly_started = std::time::Instant::now();
    let assembled = crate::history::build_messages_with_history_count(
        request.system_prompt.as_deref(),
        &request.context_blocks,
        &request.prompt,
        &request.history,
        limits.context_byte_budget,
        context_preamble,
    );
    sink.metric(AgentMetric::Phase {
        phase: AgentMetricPhase::MessageAssembly,
        elapsed_ns: super::attempt_metrics::duration_ns(assembly_started.elapsed()),
        outcome: if assembled.is_ok() {
            AgentMetricOutcome::Succeeded
        } else {
            AgentMetricOutcome::Failed
        },
    })
    .await;
    let (mut messages, ordinary_history_pairs, protected_prefix_len) = assembled?;
    // The operator's images ride the turn's own user message, the last of the
    // protected prefix; nothing else carries them.
    if let Some(current) = messages.get_mut(protected_prefix_len - 1) {
        current.images = user_images;
    }
    let progress = limits.progress.map(ProgressClassifier::new);
    let mut state = RunState {
        mailbox,
        background,
        checks,
        pending_steered: 0,
        progress,
        progress_report,
        background_wait,
        final_turn: None,
        last_assistant_text: String::new(),
        provider,
        tools,
        request,
        definitions,
        limits,
        approval,
        sink,
        cancellation,
        request_preflight,
        effect_admission,
        require_physical_effect_admission,
        conversation_correlation,
        invocation_correlation,
        actor_correlation,
        request_ordinal: 0,
        assistant_replies_in_run: false,
        consecutive_stream_cuts: 0,
        previous_diagnostic_failure: false,
        messages,
        history_stub: super::output::HistoryStubState::default(),
        checkpoint: super::coding_checkpoint::CodingCheckpoint::with_authority(
            authority_refusal_context,
        ),
        ordinary_history_pairs,
        protected_prefix_len,
        events: Vec::new(),
        used_bounded_sql_query: false,
        tool_metadata: Vec::new(),
        usage: TokenUsage::default(),
        continuation_count: 0,
        pending_continuation: None,
        // Calls that failed during this run — SQL statements keyed on the
        // statement exactly as submitted, other tools on (tool, arguments) — so a
        // byte-identical re-submission is refused rather than re-executed (loop
        // invariant for the "do not repeat a failed call" advice the model does
        // not always obey).
        failed: super::failed_statements::FailedStatements::new(),
        // The last statement that completed successfully, so a run that exhausts its
        // budget without nominating can still surface its best available answer.
        last_successful_sql: None,
        designation: super::designation::State::new(),
    };
    if let Some(background) = &state.background {
        background.reclaim();
    }
    if let Some(checks) = &state.checks {
        checks.begin_run();
    }
    loop {
        if let Some(mailbox) = state.mailbox.as_mut() {
            let delivered = mailbox
                .boundary(&state.cancellation, &mut state.messages, state.tools)
                .await?;
            // The words are in the conversation, but only an accepted request
            // carries them: `receive` reports `Steered` once it is about to
            // send, so a run that stops first leaves the front holding them.
            state.pending_steered = state.pending_steered.saturating_add(delivered);
        }
        if let Some(checks) = &state.checks {
            checks.poll(&state.cancellation).await;
        }
        // Finished background helpers join at the same boundary. Like a steer,
        // a result is reported only once a request carrying it is accepted.
        if let Some(background) = &state.background {
            background.deliver(&mut state.messages);
        }
        if let Err(error) = admission.check(&state.cancellation) {
            if let Some(dimension) = admission.stopped_dimension(&error, &state.cancellation) {
                return Ok(budget_output(
                    dimension,
                    &mut state.events,
                    state.sink,
                    PartialOutput {
                        usage: state.usage,
                        used_bounded_sql_query: state.used_bounded_sql_query,
                        tool_metadata: state.tool_metadata,
                        answer_sql: state.designation.sql.clone().or(state.last_successful_sql),
                        answer: String::new(),
                    },
                )
                .await);
            }
            return Err(error);
        }
        if admission.legacy.turn_limit(state.limits.max_turns) {
            let first_request = state.first_request();
            return salvage::salvage(
                state.provider,
                &state.request.model,
                &mut state.messages,
                &mut state.history_stub,
                &mut state.ordinary_history_pairs,
                &mut state.protected_prefix_len,
                &[],
                &mut state.pending_steered,
                state.background.as_ref(),
                &state.checkpoint,
                state.limits.context_byte_budget,
                state.request_preflight,
                state.sink,
                &state.cancellation,
                &mut state.events,
                &mut state.usage,
                admission,
                state.used_bounded_sql_query,
                state.tool_metadata,
                state.designation.sql.clone().or(state.last_successful_sql),
                state.effect_admission,
                state.require_physical_effect_admission,
                state.conversation_correlation,
                state.invocation_correlation,
                state.actor_correlation,
                state.request_ordinal.saturating_add(1),
                first_request,
                deferred_budget.as_ref(),
            )
            .await;
        }
        // A background run that ended since the last request is told to the
        // model here, after the turn's tool results and before the next
        // request; several exits travel as one message.
        if let Some(notice) = background::notice(state.tools) {
            // An attended surface shows the same line; other sinks drop it.
            state.sink.background_exit(&notice).await;
            state.messages.push(ChatMessage::text("user", notice));
        }
        refresh_turn_note(&mut state.messages, state.tools.turn_context_note());
        // A surface whose list can grow re-states it here: the coding root
        // advertises the two calls that reach a background run only once this
        // job has started one, so the list the run began with is not the list
        // every later request carries.
        if state.final_turn.is_none()
            && let Some(definitions) = state.tools.advertised_definitions()
        {
            state.definitions = definitions;
        }
        if let Some(output) = turn::run(&mut state, admission, deferred_budget.as_ref()).await? {
            // The answering turn is a model turn too, so the report counts it;
            // any guard it would trip is ignored because the run is ending.
            state.finish_progress_turn();
            // A final turn that answers returns `Ok`; the stop that started
            // the wind-down must still travel to the caller.
            let stop = state
                .final_turn
                .as_ref()
                .map(|final_turn| final_turn.stop.clone());
            state.publish_progress(stop);
            return Ok(output);
        }
        // The final turn after a progress stop is bounded: the model gets one
        // chance to update the checklist and one to write its summary, and
        // then the job ends with whatever it produced.
        if let Some(final_turn) = state.final_turn.as_mut() {
            final_turn.turns_left = final_turn.turns_left.saturating_sub(1);
            if final_turn.turns_left != 0 {
                continue;
            }
            let stop = final_turn.stop.clone();
            // This wind-down turn ran; count it before the forced end.
            state.finish_progress_turn();
            state.publish_progress(Some(stop));
            return Ok(state.final_output());
        }
        // The same call failing again and again offers the run to the stronger
        // endpoint before any guard stops it.
        if state.final_turn.is_none()
            && state.take_failure_streak()
            && state
                .escalate(crate::EscalationTrigger::RepeatedFailure)
                .await
        {
            continue;
        }
        if let Some(stop) = state.take_pending_stop() {
            // A non-progress verdict is offered to the stronger endpoint first;
            // only when it does not move does the run wind down.
            if stop.kind.is_progress() && state.escalate(crate::EscalationTrigger::NoProgress).await
            {
                continue;
            }
            state.begin_final_turn(stop);
            continue;
        }
        if let Some(stop) = state.finish_progress_turn() {
            if stop.kind.is_progress() {
                if state.escalate(crate::EscalationTrigger::NoProgress).await {
                    continue;
                }
                state.begin_final_turn(stop);
                continue;
            }
            return Err(AgentError::Progress(Box::new(stop)));
        }
    }
}
